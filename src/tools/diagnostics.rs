//! Interpret one adb result. These helpers never run a command or poll a device.
use serde_json::{Value, json};

fn next_step(state: &str) -> &'static str {
    match state {
        "authorizing" => {
            "Authorization is in progress. Wait for it to finish, then recheck phone.list on the same host with approval."
        }
        "unauthorized" => {
            "Check the debugging prompt on the device. Approve only an intended connection, then recheck phone.list on the same host with approval."
        }
        "offline" => {
            "Check the device connection and recheck phone.list on the same host before issuing commands."
        }
        "mixed" | "selection_required" => {
            "Review phone.list on the same host and select an online serial explicitly. Check pending devices separately."
        }
        "device" => {
            "Use the intended serial from phone.list on this host. Online transport alone does not establish boot or app readiness."
        }
        "empty" | "not_found" => {
            "Check the selected host and connection before requesting an approved phone.list again."
        }
        "server_start_failed" => {
            "Check the host's adb service before another approved phone.list. No device state was confirmed."
        }
        _ => "Review the raw phone.list output on the selected host. Device readiness is unknown.",
    }
}

/// Count only records following an intact adb listing header. Missing data
/// must never pass as an empty device list.
pub fn summarize_adb_devices(stdout: &str) -> Value {
    let invalid = || {
        json!({
            "verified": false, "state": "unverified", "next_step": next_step("unverified"),
            "total": null, "online": null, "offline": null, "unauthorized": null,
            "authorizing": null, "other": null,
            "command_status_note": "The command exited successfully but the device list could not be verified."
        })
    };
    let mut lines = stdout
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.starts_with("* daemon "));
    if lines.next() != Some("List of devices attached") {
        return invalid();
    }
    let (mut online, mut offline, mut unauthorized, mut authorizing, mut other) = (0, 0, 0, 0, 0);
    for line in lines {
        let mut parts = line.split_whitespace();
        let (Some(serial), Some(state)) = (parts.next(), parts.next()) else {
            return invalid();
        };
        if line == "List of devices attached" || matches!(serial, "adb:" | "error:" | "*") {
            return invalid();
        }
        match state {
            "device" => online += 1,
            "offline" => offline += 1,
            "unauthorized" => unauthorized += 1,
            "authorizing" => authorizing += 1,
            _ => other += 1,
        }
    }
    let total = online + offline + unauthorized + authorizing + other;
    let state = if total == 0 {
        "empty"
    } else if online == total {
        if total > 1 {
            "selection_required"
        } else {
            "device"
        }
    } else if authorizing == total {
        "authorizing"
    } else if unauthorized == total {
        "unauthorized"
    } else if offline == total {
        "offline"
    } else if other == total {
        "other"
    } else {
        "mixed"
    };
    json!({
        "verified": true, "state": state, "next_step": next_step(state),
        "total": total, "online": online, "offline": offline,
        "unauthorized": unauthorized, "authorizing": authorizing, "other": other,
        "command_status_note": "status='ok' means the adb devices command succeeded. It does not mean a phone is connected or fully booted."
    })
}

pub(super) fn startup_report(stderr: &str) -> &'static str {
    let mut state = "not_reported";
    for line in stderr.lines() {
        let text = line
            .trim()
            .trim_start_matches('*')
            .trim()
            .to_ascii_lowercase();
        if text.contains("failed to start daemon") || text.contains("could not start daemon") {
            state = "failed";
        } else if text.starts_with("daemon started successfully") {
            state = "started";
        } else if text.starts_with("daemon not running") && text.contains("starting") {
            state = "attempted";
        }
    }
    state
}

pub(super) fn device_issue(stderr: &str, startup: &str) -> Option<Value> {
    let text = stderr.to_ascii_lowercase();
    let state = if startup == "failed" {
        "server_start_failed"
    } else if text.contains("more than one device") {
        "selection_required"
    } else if text.contains("device unauthorized") {
        "unauthorized"
    } else if text.contains("device authorizing") || text.contains("device still authorizing") {
        "authorizing"
    } else if text.contains("device offline") {
        "offline"
    } else if text.contains("no devices/emulators found") || text.contains("device not found") {
        "not_found"
    } else {
        return None;
    };
    Some(json!({"state":state,"next_step":next_step(state)}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separate_authorization_from_offline_and_unknown() {
        let result = summarize_adb_devices(
            "* daemon started successfully\r\nList of devices attached\r\na authorizing\r\nb unauthorized\r\nc recovery\r\nd offline\r\n",
        );
        assert_eq!(result["state"], "mixed");
        assert_eq!(result["authorizing"], 1);
        assert_eq!(result["unauthorized"], 1);
        assert_eq!(result["offline"], 1);
        assert_eq!(result["other"], 1);
        assert_eq!(result["total"], 4);
        let two = summarize_adb_devices("List of devices attached\nA device\nB device");
        assert_eq!(two["state"], "selection_required");
    }

    #[test]
    fn never_infer_empty_from_missing_or_truncated_lists() {
        for data in [
            "",
            "List of devices",
            "adb: error",
            "List of devices attached\nx",
            "List of devices attached\nadb: error",
        ] {
            let summary = summarize_adb_devices(data);
            assert_eq!(summary["verified"], false);
            assert!(summary["total"].is_null());
        }
        let empty = summarize_adb_devices("List of devices attached\r\n\r\n");
        assert_eq!(empty["state"], "empty");
        assert_eq!(empty["verified"], true);
    }

    #[test]
    fn startup_reports_are_independent_of_device_state() {
        let start = "* daemon not running; starting now at tcp:5037";
        assert_eq!(startup_report(""), "not_reported");
        assert_eq!(startup_report(start), "attempted");
        assert_eq!(
            startup_report(&format!("{start}\n* daemon started successfully")),
            "started"
        );
        assert_eq!(
            startup_report(&format!("{start}\nadb: failed to start daemon")),
            "failed"
        );
        assert_eq!(
            device_issue("error: device unauthorized", "started").unwrap()["state"],
            "unauthorized"
        );
        assert!(device_issue("no diagnostic matches", "not_reported").is_none());
    }
}
