use serde_json::{Value, json};
use std::process::Stdio;
use std::time::Duration;
use thiserror::Error;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::process::Command;
#[derive(Debug, Error)]
pub enum PhoneError {
    #[error("APPROVAL_REQUIRED: {0} changes state; pass confirm=true after user approval")]
    ApprovalRequired(String),
    #[error("{0} is not installed or not on PATH (set {1} to its path)")]
    NotInstalled(String, String),
    #[error("{0}")]
    InvalidArgument(String),
    #[error("unknown tool: {0}")]
    UnknownTool(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}
pub struct Program {
    pub tool: &'static str,
    pub name: &'static str,
    pub command: &'static str,
    pub env_key: &'static str,
    pub description: &'static str,
    pub read_only: bool,
    pub fixed_args: &'static [&'static str],
}
impl Program {
    pub fn supports_serial(&self) -> bool {
        self.command == "adb" && self.tool != "phone.list"
    }

    pub fn validated_serial<'a>(
        &self,
        serial: Option<&'a str>,
    ) -> Result<Option<&'a str>, PhoneError> {
        let Some(serial) = serial else {
            return Ok(None);
        };
        if !self.supports_serial() {
            return Err(PhoneError::InvalidArgument(format!(
                "serial is unsupported for {}",
                self.tool
            )));
        }
        let serial = serial.trim();
        if serial.is_empty() || serial.starts_with('-') || serial.contains('\0') {
            return Err(PhoneError::InvalidArgument(
                "serial must be non-empty and contain neither a leading '-' nor a NUL".into(),
            ));
        }
        Ok(Some(serial))
    }
}

pub const PROGRAMS: &[Program] = &[
    Program {
        tool: "phone.list",
        name: "adb (list)",
        command: "adb",
        env_key: "JOONS_PHONE_ADB_CMD",
        description: "List Android devices connected to this host (adb devices -l). The result names the executing host. status='ok' means the adb devices command succeeded, not that a phone is connected or fully booted (0 devices, offline, or unauthorized entries still exit 0; inspect stdout and device_summary). The readOnlyHint covers the default local server probe only. A reply does not guarantee compatibility. With explicit approval, confirm=true runs adb and may start or restart the server. adb_server_not_running and adb_server_unknown are not zero-device results and return ok=false with isError=true. Inspect device_summary.verified and state for pending authorization, offline or empty results. Review adb_server.startup_report for startup messages. Requires host adb; a missing program returns NOT_CONFIGURED. Availability depends on the selected target PC.",
        read_only: true,
        fixed_args: &["devices", "-l"],
    },
    Program {
        tool: "phone.status",
        name: "adb (status)",
        command: "adb",
        env_key: "JOONS_PHONE_ADB_CMD",
        description: "Phone battery/status on this host via adb shell dumpsys battery. Pass optional serial (from phone.list) to target a specific device when multiple phones are connected. The result names the executing host. The readOnlyHint covers the default local server probe only. A reply does not guarantee compatibility. With explicit approval, confirm=true runs adb and may start or restart the server. Raw Android units: temperature is tenths of C, voltage is mV, Charge counter is uAh. If the output indicates frozen/stopped updates, numeric fields are not verified live readings. On failure inspect device_issue and adb_server.startup_report. Recheck authorization with an approved phone.list on the same host. Unconfirmed adb state returns ok=false with isError=true. Requires host adb; a missing program returns NOT_CONFIGURED. Availability depends on the selected target PC.",
        read_only: true,
        fixed_args: &["shell", "dumpsys", "battery"],
    },
    Program {
        tool: "phone.screenshot",
        name: "adb (screenshot)",
        command: "adb",
        env_key: "JOONS_PHONE_ADB_CMD",
        description: "Capture phone screen on this host via adb exec-out screencap. Returns the PNG as MCP image content plus metadata by default (pass include_base64_in_json=true for legacy JSON base64). Pass optional serial (from phone.list) when multiple phones are connected. The result names the executing host. The readOnlyHint covers the default local server probe only. A reply does not guarantee compatibility. With explicit approval, confirm=true runs adb and may start or restart the server. Unconfirmed adb state returns ok=false with isError=true. Requires host adb; a missing program returns NOT_CONFIGURED. Availability depends on the selected target PC.",
        read_only: true,
        fixed_args: &["exec-out", "screencap", "-p"],
    },
    Program {
        tool: "phone.tap",
        name: "adb (tap)",
        command: "adb",
        env_key: "JOONS_PHONE_ADB_CMD",
        description: "Tap a point on the selected device. Pass coordinates as strings in args, for example [\"100\",\"200\"]. Approval required.",
        read_only: false,
        fixed_args: &["shell", "input", "tap"],
    },
    Program {
        tool: "phone.swipe",
        name: "adb (swipe)",
        command: "adb",
        env_key: "JOONS_PHONE_ADB_CMD",
        description: "Swipe on the selected device. Pass x1, y1, x2, y2 and optional duration in ms as strings in args, for example [\"100\",\"500\",\"100\",\"200\",\"300\"]. Approval required.",
        read_only: false,
        fixed_args: &["shell", "input", "swipe"],
    },
    Program {
        tool: "phone.type",
        name: "adb (type)",
        command: "adb",
        env_key: "JOONS_PHONE_ADB_CMD",
        description: "Use ADB input text for non-sensitive text. Non-ASCII input may be dropped. The reply masks args. Approval required.",
        read_only: false,
        fixed_args: &["shell", "input", "text"],
    },
    Program {
        tool: "phone.app_launch",
        name: "adb (app launch)",
        command: "adb",
        env_key: "JOONS_PHONE_ADB_CMD",
        description: "Launch app package via adb monkey. Args: [\"<package>\", \"1\"] (package first, then optional flags and event count). Approval required.",
        read_only: false,
        fixed_args: &["shell", "monkey", "-p"],
    },
    Program {
        tool: "phone.app_install",
        name: "adb (app install)",
        command: "adb",
        env_key: "JOONS_PHONE_ADB_CMD",
        description: "Install an APK using adb install. Pass args with the APK path on the selected target PC. Approval required.",
        read_only: false,
        fixed_args: &["install"],
    },
    Program {
        tool: "phone.file_push",
        name: "adb (file push)",
        command: "adb",
        env_key: "JOONS_PHONE_ADB_CMD",
        description: "Push an existing file from the selected target_pc to Android with adb push. Approval required before transfer. Pass args such as [\"report.txt\",\"/sdcard/Download/report.txt\"]. Chat attachments must already be on that PC.",
        read_only: false,
        fixed_args: &["push"],
    },
    Program {
        tool: "phone.file_pull",
        name: "adb (file pull)",
        command: "adb",
        env_key: "JOONS_PHONE_ADB_CMD",
        description: "Pull file from phone via adb pull onto the selected target PC (pass explicit remote and local destination paths). Approval required.",
        read_only: false,
        fixed_args: &["pull"],
    },
    Program {
        tool: "phone.scrcpy",
        name: "scrcpy",
        command: "scrcpy",
        env_key: "JOONS_PHONE_SCRCPY_CMD",
        description: "Mirror/control phone screen with scrcpy GUI window on the selected target PC (does not stream video over MCP). Choose a device with --serial in scrcpy args. This opens a window on the target PC. Approval required. A 2026-12-29 check found scrcpy --help on JOONS-FRANKFURT, JOONS-TOKYO, JOONS-BRAIN and JOONS-SOUL. Other targets may differ. A missing program returns NOT_CONFIGURED. Help output may be truncated.",
        read_only: false,
        fixed_args: &[],
    },
    Program {
        tool: "phone.maestro",
        name: "Maestro",
        command: "maestro",
        env_key: "JOONS_PHONE_MAESTRO_CMD",
        description: "Run a short Maestro command. The wrapper stops waiting after 20 seconds and returns a TIMEOUT error; a timeout leaves the test result unknown. Approval required. A 2026-12-29 check found Maestro --help on JOONS-FRANKFURT, JOONS-BRAIN and JOONS-SOUL; JOONS-TOKYO did not finish within the client wait. A missing program returns NOT_CONFIGURED.",
        read_only: false,
        fixed_args: &[],
    },
    Program {
        tool: "phone.appium",
        name: "Appium",
        command: "appium",
        env_key: "JOONS_PHONE_APPIUM_CMD",
        description: "Run a finite Appium command with a 60-second deadline. No persistent server address or session is returned. Approval required. A 2026-12-29 check found Appium --help on JOONS-FRANKFURT, JOONS-BRAIN and JOONS-SOUL; JOONS-TOKYO failed. A missing program returns NOT_CONFIGURED.",
        read_only: false,
        fixed_args: &[],
    },
    Program {
        tool: "phone.mobile_mcp",
        name: "Mobile MCP",
        command: "mobile-mcp",
        env_key: "JOONS_PHONE_MOBILE_MCP_CMD",
        description: "Run a finite mobile-mcp command with stdin closed and a 60-second deadline. Set JOONS_PHONE_MOBILE_MCP_CMD to the installed executable. This wrapper cannot maintain an MCP session. Approval required. A 2026-12-29 check found mobile-mcp missing on JOONS-FRANKFURT, JOONS-TOKYO, JOONS-BRAIN and JOONS-SOUL. A missing program returns NOT_CONFIGURED.",
        read_only: false,
        fixed_args: &[],
    },
    Program {
        tool: "phone.artemis",
        name: "ARTEMIS",
        command: "artemis",
        env_key: "JOONS_PHONE_ARTEMIS_CMD",
        description: "Google ARTEMIS / JOONS phone app registry bridge. Approval required. A 2026-12-29 check found ARTEMIS missing on JOONS-FRANKFURT, JOONS-TOKYO, JOONS-BRAIN and JOONS-SOUL. A missing program returns NOT_CONFIGURED.",
        read_only: false,
        fixed_args: &[],
    },
];
pub fn program(tool: &str) -> Option<&'static Program> {
    PROGRAMS.iter().find(|p| p.tool == tool)
}

pub const DEFAULT_WAIT_SECS: u64 = 60;
pub const MAESTRO_WAIT_SECS: u64 = 20;
const MAX_OUTPUT_CHARS: usize = 32_768;

pub fn wait_limit_secs(tool: &str) -> u64 {
    if tool == "phone.maestro" {
        MAESTRO_WAIT_SECS
    } else {
        DEFAULT_WAIT_SECS
    }
}

fn cap_output(text: String) -> (String, bool) {
    if let Some((idx, _)) = text.char_indices().nth(MAX_OUTPUT_CHARS) {
        (text[..idx].to_string(), true)
    } else {
        (text, false)
    }
}

pub fn failure_payload(
    p: &Program,
    args: &[String],
    status: &str,
    error_code: &str,
    error: &str,
    extra: Value,
) -> Value {
    let command = std::env::var(p.env_key).unwrap_or_else(|_| p.command.to_string());
    let reported_args = if p.tool == "phone.type" {
        vec!["[redacted]".to_owned(); args.len()]
    } else {
        args.to_vec()
    };
    let mut result = json!({
        "schema_version": crate::SCHEMA_VERSION,
        "tool": p.tool,
        "program": p.name,
        "command": command,
        "fixed_args": p.fixed_args,
        "args": reported_args,
        "host": host_info(),
        "ok": false,
        "status": status,
        "error_code": error_code,
        "error": error,
        "exit_code": null,
        "stdout": "",
        "stderr": error,
    });
    if let Some(extra) = extra.as_object() {
        for (key, value) in extra {
            result[key] = value.clone();
        }
    }
    result
}

/// Hostname of the machine executing this module, so a result such as
/// "0 devices" can never be mistaken for another PC's devices.
/// `JOONS_HOSTNAME` lets a gateway/operator inject a stable node name;
/// otherwise the OS name is used (COMPUTERNAME on Windows, HOSTNAME or
/// /etc/hostname on Linux).
fn hostname_from(get: impl Fn(&str) -> Option<String>) -> String {
    for key in ["JOONS_HOSTNAME", "COMPUTERNAME", "HOSTNAME"] {
        if let Some(v) = get(key) {
            let v = v.trim();
            if !v.is_empty() {
                return v.to_string();
            }
        }
    }
    if let Ok(v) = std::fs::read_to_string("/etc/hostname") {
        let v = v.trim();
        if !v.is_empty() {
            return v.to_string();
        }
    }
    "unknown".to_string()
}

mod diagnostics;
pub use diagnostics::summarize_adb_devices;

pub fn host_info() -> Value {
    json!({
        "hostname": hostname_from(|k| std::env::var(k).ok()),
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
    })
}

/// Only probe the IPv4 loopback endpoint we can identify unambiguously.
/// Never reinterpret a remote or unsupported socket as a local server.
fn adb_server_port_from(
    port_env: Option<&str>,
    socket_env: Option<&str>,
    address_env: Option<&str>,
) -> Option<u16> {
    if let Some(socket) = socket_env {
        let target = socket.strip_prefix("tcp:")?;
        let digits = match target.rsplit_once(':') {
            Some(("localhost" | "127.0.0.1", port)) => port,
            None => target,
            _ => return None,
        };
        return digits.parse::<u16>().ok().filter(|p| *p != 0);
    }
    if !matches!(address_env, None | Some("localhost" | "127.0.0.1")) {
        return None;
    }
    match port_env {
        None | Some("") => Some(5037),
        Some(value) => value.trim().parse::<u16>().ok().filter(|p| *p != 0),
    }
}

fn adb_server_port() -> Option<u16> {
    let port = std::env::var_os("ANDROID_ADB_SERVER_PORT");
    let socket = std::env::var_os("ADB_SERVER_SOCKET");
    let address = std::env::var_os("ANDROID_ADB_SERVER_ADDRESS");
    adb_server_port_from(
        port.as_ref().map(|v| v.to_str().unwrap_or_default()),
        socket.as_ref().map(|v| v.to_str().unwrap_or_default()),
        address.as_ref().map(|v| v.to_str().unwrap_or_default()),
    )
}

/// True only if an adb server already answers on 127.0.0.1:<port>.
/// `adb devices` (and every other adb client command) silently starts
/// the server daemon when none is running; there is no --no-daemon
/// client flag (`adb server nodaemon` runs a server, it does not list
/// devices). So a read-only tool must check first and not invoke adb
/// at all when no server is up. The check speaks the adb wire protocol
/// (host:version) so an unrelated listener on the port is not mistaken
/// for an adb server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AdbServerProbe {
    Running(u16),
    NotRunning,
    UnknownTimeout,
    UnknownError,
}

async fn probe_adb_server_with_timeout(port: u16, limit: Duration) -> AdbServerProbe {
    let probe = async {
        let mut stream = match TcpStream::connect(("127.0.0.1", port)).await {
            Ok(s) => s,
            Err(e) if e.kind() == std::io::ErrorKind::ConnectionRefused => {
                return AdbServerProbe::NotRunning;
            }
            Err(_) => return AdbServerProbe::UnknownError,
        };
        if stream.write_all(b"000Chost:version").await.is_err() {
            return AdbServerProbe::UnknownError;
        }
        let mut buf = [0u8; 4];
        if stream.read_exact(&mut buf).await.is_err() {
            return AdbServerProbe::UnknownError;
        }
        // A bare OKAY is not a complete host:version response.
        let mut payload = [0; 8];
        if &buf != b"OKAY"
            || stream.read_exact(&mut payload).await.is_err()
            || &payload[..4] != b"0004"
            || !payload[4..].iter().all(u8::is_ascii_hexdigit)
        {
            return AdbServerProbe::UnknownError;
        }
        match std::str::from_utf8(&payload[4..])
            .ok()
            .and_then(|v| u16::from_str_radix(v, 16).ok())
        {
            Some(version) => AdbServerProbe::Running(version),
            None => AdbServerProbe::UnknownError,
        }
    };
    tokio::time::timeout(limit, probe)
        .await
        .unwrap_or(AdbServerProbe::UnknownTimeout)
}

async fn probe_adb_server(port: u16) -> AdbServerProbe {
    probe_adb_server_with_timeout(port, Duration::from_millis(2500)).await
}

/// PNG stdout must never go through lossy UTF-8: return it base64
/// (external `base64` crate) so MCP can carry it as image content.
fn screenshot_image(stdout: &[u8]) -> Option<Value> {
    use base64::Engine;
    const PNG_IEND: &[u8] = b"\x00\x00\x00\x00IEND\xaeB`\x82";
    if !stdout.starts_with(b"\x89PNG\r\n\x1a\n") || !stdout.ends_with(PNG_IEND) {
        return None;
    }
    Some(json!({
        "mime_type": "image/png",
        "bytes": stdout.len(),
        "data_base64": base64::engine::general_purpose::STANDARD.encode(stdout),
    }))
}

pub async fn run(tool: &str, args: &[String], confirm: bool) -> Result<Value, PhoneError> {
    run_with_serial(tool, args, confirm, None).await
}

pub async fn run_with_serial(
    tool: &str,
    args: &[String],
    confirm: bool,
    serial: Option<&str>,
) -> Result<Value, PhoneError> {
    let p = program(tool).ok_or_else(|| PhoneError::UnknownTool(tool.to_string()))?;
    let applied_serial = p.validated_serial(serial)?;
    if !p.read_only && !confirm {
        return Err(PhoneError::ApprovalRequired(p.name.to_string()));
    }
    if tool == "phone.app_install" && !args.iter().any(|arg| !arg.trim().is_empty()) {
        return Err(PhoneError::InvalidArgument(
            "adb install requires args with an APK path on the target PC".into(),
        ));
    }
    if tool == "phone.file_pull" && !has_pull_destination(args) {
        return Err(PhoneError::InvalidArgument(
            "adb pull requires a remote source and explicit local destination".into(),
        ));
    }
    let command = std::env::var(p.env_key).unwrap_or_else(|_| p.command.to_string());
    let is_adb = p.command == "adb";
    let port = if is_adb { adb_server_port() } else { None };
    let address = port.map(|p| format!("127.0.0.1:{p}"));
    if is_adb && p.read_only && !confirm {
        // Even a valid reply cannot rule out an incompatible client restarting
        // the server, or the server disappearing before the client connects.
        let probe = match port {
            Some(port) => Some(probe_adb_server(port).await),
            None => None,
        };
        let version = match probe {
            Some(AdbServerProbe::Running(version)) => Some(version),
            _ => None,
        };
        let (status, running, state, note) = match probe {
            None => (
                "adb_server_unknown",
                None,
                "unsupported_socket",
                "This adb endpoint cannot be checked by the local probe. No connection was attempted.",
            ),
            Some(AdbServerProbe::NotRunning) => (
                "adb_server_not_running",
                Some(false),
                "connection_refused",
                "The local connection was refused.",
            ),
            Some(AdbServerProbe::Running(_)) => (
                "adb_server_unknown",
                Some(true),
                "compatibility_unverified",
                "A local adb server replied. Client compatibility and continued availability are unknown.",
            ),
            Some(AdbServerProbe::UnknownTimeout) => (
                "adb_server_unknown",
                None,
                "timeout",
                "The local adb probe timed out.",
            ),
            Some(AdbServerProbe::UnknownError) => (
                "adb_server_unknown",
                None,
                "probe_error",
                "No valid local adb version response was received.",
            ),
        };
        let note = format!(
            "{note} No adb command was run. Device state is unknown. Pass confirm=true only with user approval for a possible server start or restart."
        );
        return Ok(json!({
            "schema_version": crate::SCHEMA_VERSION, "tool": p.tool, "program": p.name,
            "command": command, "fixed_args": p.fixed_args, "args": args, "host": host_info(),
            "ok": false, "status": status, "error": note, "exit_code": null, "stdout": "", "stderr": "",
            "adb_server": {
                "running": running, "probe_state": state, "started_by_this_call": false,
                "protocol_version": version,
                "address": address,
                "note": note,
            },
        }));
    }
    let mut cmd = background_async(&command);
    cmd.kill_on_drop(true);
    if let Some(s) = applied_serial {
        cmd.args(["-s", s]);
    }
    let wait_secs = wait_limit_secs(p.tool);
    let output = tokio::time::timeout(
        Duration::from_secs(wait_secs),
        cmd.args(p.fixed_args)
            .args(args)
            .stdin(Stdio::null())
            .output(),
    )
    .await
    .map_err(|_| {
        PhoneError::Io(std::io::Error::new(
            std::io::ErrorKind::TimedOut,
            format!("{} timed out after {wait_secs}s", p.name),
        ))
    })?
    .map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            PhoneError::NotInstalled(p.name.to_string(), p.env_key.to_string())
        } else {
            PhoneError::Io(e)
        }
    })?;
    let image = if p.tool == "phone.screenshot" {
        screenshot_image(&output.stdout)
    } else {
        None
    };
    let redacted;
    let reported_args = if p.tool == "phone.type" {
        redacted = vec!["[redacted]".to_owned(); args.len()];
        redacted.as_slice()
    } else {
        args
    };
    let stdout_raw = if image.is_some() {
        String::new()
    } else {
        String::from_utf8_lossy(&output.stdout).into_owned()
    };
    let (stdout, stdout_truncated) = if image.is_some() {
        (stdout_raw, false)
    } else {
        cap_output(stdout_raw)
    };
    let (stderr, stderr_truncated) =
        cap_output(String::from_utf8_lossy(&output.stderr).into_owned());
    let success = output.status.success();
    let mut result = json!({"schema_version": crate::SCHEMA_VERSION, "tool": p.tool, "program": p.name,
        "command": command, "fixed_args": p.fixed_args, "args": reported_args,
        "host": host_info(),
        "ok": success,
        "status": if success { "ok" } else { "error" },
        "exit_code": output.status.code(),
        "stdout": stdout,
        "stderr": stderr,
        "truncated": stdout_truncated || stderr_truncated});
    if !success {
        let stderr_text = result["stderr"].as_str().unwrap_or("");
        result["error"] = json!(if stderr_text.is_empty() {
            format!("{} exited with code {:?}", p.name, output.status.code())
        } else {
            stderr_text.to_string()
        });
        result["error_code"] = json!("EXIT_NONZERO");
    }
    if p.tool == "phone.list" && success {
        let stdout_text = result["stdout"].as_str().unwrap_or("");
        let summary = summarize_adb_devices(stdout_text);
        if summary["verified"] != true {
            result["ok"] = json!(false);
            result["error"] = json!(
                "The adb devices command exited successfully but the device list could not be verified."
            );
            result["error_code"] = json!("UNVERIFIED_DEVICE_LIST");
        }
        result["device_summary"] = summary;
    }
    if let Some(s) = applied_serial {
        result["serial"] = json!(s);
    }
    if p.supports_serial()
        && applied_serial.is_none()
        && !output.status.success()
        && result["stderr"]
            .as_str()
            .is_some_and(|s| s.to_ascii_lowercase().contains("more than one device"))
    {
        result["device_selection_required"] = json!(true);
        result["selection_hint"] = json!(
            "Multiple Android devices are connected on this host. Run phone.list to inspect device serials and retry with serial='<device_serial>'."
        );
    }
    if let Some(image) = image {
        result["image"] = image;
    }
    if is_adb {
        let stderr = result["stderr"].as_str().unwrap_or("");
        let startup = diagnostics::startup_report(stderr);
        let mismatch = stderr.lines().any(|line| {
            let msg = line.to_ascii_lowercase();
            msg.contains("adb server version") && msg.contains("doesn't match")
        });
        if p.read_only
            && !output.status.success()
            && let Some(issue) = diagnostics::device_issue(stderr, startup)
        {
            result["device_issue"] = issue;
        }
        result["adb_server"] = json!({
            "startup_report": startup,
            "version_mismatch_reported": mismatch,
            "probe_state": "not_checked",
            "started_by_this_call": null,
            "address": address,
        });
    }
    Ok(result)
}

/// Keep CLI children off the interactive desktop, including redirected commands.
fn background_async(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let command = Command::new(program);
    #[cfg(windows)]
    {
        let mut command = command;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        command
    }
    #[cfg(not(windows))]
    command
}

#[cfg(test)]
mod tests {
    use super::*;
    // Env-mutating tests share process env; serialize them.
    static ENV_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    #[test]
    fn catalog_covers_all_programs() {
        assert_eq!(PROGRAMS.len(), 15);
        assert!(program("phone.list").is_some());
        assert!(program("phone.mobile_mcp").is_some());
    }

    #[test]
    fn phone_list_device_summary_distinguishes_online_empty_and_offline() {
        let empty = summarize_adb_devices("List of devices attached\n\n");
        assert_eq!(empty["total"], 0);
        assert_eq!(empty["online"], 0);
        assert_eq!(empty["offline"], 0);

        let mixed = summarize_adb_devices(
            "List of devices attached\nR3CN123456 device usb:1-1 model:SM_S928\nemulator-5554 offline transport_id:2\nabc999 unauthorized\n",
        );
        assert_eq!(mixed["total"], 3);
        assert_eq!(mixed["online"], 1);
        assert_eq!(mixed["offline"], 1);
        assert_eq!(mixed["unauthorized"], 1);
        assert_eq!(mixed["other"], 0);
        assert!(
            mixed["command_status_note"]
                .as_str()
                .unwrap()
                .contains("does not mean a phone is connected")
        );
    }

    #[test]
    fn hostname_prefers_injected_then_os_name() {
        let get = |k: &str| match k {
            "JOONS_HOSTNAME" => Some(" JOONS-BRAIN ".to_string()),
            "COMPUTERNAME" => Some("OTHER".to_string()),
            _ => None,
        };
        assert_eq!(hostname_from(get), "JOONS-BRAIN");
        let get = |k: &str| match k {
            "COMPUTERNAME" => Some("JOONS-DSKT".to_string()),
            _ => None,
        };
        assert_eq!(hostname_from(get), "JOONS-DSKT");
        let info = host_info();
        assert!(!info["hostname"].as_str().unwrap().is_empty());
        assert_eq!(info["os"], std::env::consts::OS);
    }

    #[test]
    fn adb_port_from_env() {
        assert_eq!(adb_server_port_from(None, None, None), Some(5037));
        assert_eq!(
            adb_server_port_from(Some("5038"), None, Some("localhost")),
            Some(5038)
        );
        for local in ["tcp:5039", "tcp:localhost:5039", "tcp:127.0.0.1:5039"] {
            assert_eq!(
                adb_server_port_from(Some("5038"), Some(local), Some("other.invalid")),
                Some(5039)
            );
        }
        for socket in [
            "",
            "tcp:other.invalid:5039",
            "tcp:[::1]:5039",
            "tcp:localhost:0",
            "tcp:bad",
            "localfilesystem:/tmp/example",
            "tcp:0.0.0.0:5037",
        ] {
            assert_eq!(
                adb_server_port_from(Some("5038"), Some(socket), Some("localhost")),
                None,
                "{socket}"
            );
        }
        assert_eq!(adb_server_port_from(Some("junk"), None, None), None);
        assert_eq!(
            adb_server_port_from(Some(""), None, Some("127.0.0.1")),
            Some(5037)
        );
        for host in ["other.invalid", "::1", "", "0.0.0.0"] {
            assert_eq!(adb_server_port_from(None, None, Some(host)), None);
        }
    }

    // Reserve the port without listening. Closing a temporary listener
    // would leave a window for a parallel fixture to reuse its port.
    fn refused_endpoint() -> tokio::net::TcpSocket {
        let socket = tokio::net::TcpSocket::new_v4().unwrap();
        socket.bind(([127, 0, 0, 1], 0).into()).unwrap();
        socket
    }

    #[tokio::test]
    async fn adb_probe_detects_only_a_real_adb_server() {
        let closed = refused_endpoint();
        let port = closed.local_addr().unwrap().port();
        assert_eq!(probe_adb_server(port).await, AdbServerProbe::NotRunning);

        // Fake adb server answering host:version with OKAY.
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            if let Ok((mut sock, _)) = listener.accept().await {
                let mut buf = [0u8; 16];
                let _ = sock.read_exact(&mut buf).await;
                let _ = sock.write_all(b"OKAY00040029").await;
            }
        });
        assert_eq!(probe_adb_server(port).await, AdbServerProbe::Running(41));
    }

    #[tokio::test]
    async fn mutating_tool_requires_approval() {
        let err = run("phone.tap", &[], false).await.unwrap_err();
        assert!(err.to_string().contains("APPROVAL_REQUIRED"));
    }

    #[tokio::test]
    async fn unsupported_adb_sockets_never_probe_a_local_port() {
        let _guard = ENV_LOCK.lock().await;
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .unwrap();
        let port = listener.local_addr().unwrap().port();
        let saved = std::env::var_os("ADB_SERVER_SOCKET");
        unsafe {
            std::env::set_var("ADB_SERVER_SOCKET", format!("tcp:other.invalid:{port}"));
        }
        let result =
            tokio::time::timeout(Duration::from_secs(1), run("phone.list", &[], false)).await;
        match saved {
            Some(v) => unsafe { std::env::set_var("ADB_SERVER_SOCKET", v) },
            None => unsafe { std::env::remove_var("ADB_SERVER_SOCKET") },
        }
        let v = result
            .expect("should not wait for a local response")
            .unwrap();
        assert_eq!(v["status"], "adb_server_unknown");
        assert_eq!(v["ok"], false);
        assert_eq!(v["adb_server"]["probe_state"], "unsupported_socket");
        assert!(v["adb_server"]["address"].is_null());
        assert!(v["adb_server"]["running"].is_null());
        assert_eq!(v["adb_server"]["started_by_this_call"], false);
        assert!(!v.to_string().contains("other.invalid"));
        assert!(
            tokio::time::timeout(Duration::from_millis(50), listener.accept())
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn responding_server_does_not_authorize_a_client_restart() {
        let _guard = ENV_LOCK.lock().await;
        for (reply, state, version) in [
            ("OKAY00040029", "compatibility_unverified", Some(41)),
            ("OKAY00040010", "compatibility_unverified", Some(16)),
            ("OKAY", "probe_error", None),
            ("OKAY0004zzzz", "probe_error", None),
            ("FAIL", "probe_error", None),
        ] {
            let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
                .await
                .unwrap();
            let port = listener.local_addr().unwrap().port();
            let peer = tokio::spawn(async move {
                let (mut sock, _) = listener.accept().await.unwrap();
                let mut buf = [0; 16];
                sock.read_exact(&mut buf).await.unwrap();
                assert_eq!(&buf, b"000Chost:version");
                sock.write_all(reply.as_bytes()).await.unwrap();
            });
            let vars = [
                (
                    "JOONS_PHONE_ADB_CMD",
                    "joons-phone-must-not-run".to_string(),
                ),
                ("ADB_SERVER_SOCKET", format!("tcp:localhost:{port}")),
            ];
            let saved = vars.each_ref().map(|(k, _)| std::env::var_os(k));
            for (k, v) in &vars {
                unsafe { std::env::set_var(k, v) };
            }
            let result = run("phone.list", &[], false).await;
            for ((k, _), v) in vars.iter().zip(saved) {
                match v {
                    Some(v) => unsafe { std::env::set_var(k, v) },
                    None => unsafe { std::env::remove_var(k) },
                }
            }
            peer.await.unwrap();
            let v = result.unwrap();
            assert_eq!(v["status"], "adb_server_unknown");
            assert_eq!(v["ok"], false);
            assert_eq!(v["adb_server"]["probe_state"], state);
            assert_eq!(v["adb_server"]["protocol_version"], json!(version));
            assert_eq!(v["adb_server"]["started_by_this_call"], false);
            assert!(v["exit_code"].is_null());
            assert!(v.get("device_summary").is_none());
        }
    }

    #[tokio::test]
    async fn read_only_list_does_not_start_adb_server() {
        let _guard = ENV_LOCK.lock().await;
        // Point at a closed port and an existing executable: if adb
        // were invoked, the result would not be adb_server_not_running.
        let closed = refused_endpoint();
        let port = closed.local_addr().unwrap().port();
        let exe = std::env::current_exe().unwrap();
        unsafe {
            std::env::set_var("ANDROID_ADB_SERVER_PORT", port.to_string());
            std::env::set_var("JOONS_PHONE_ADB_CMD", &exe);
            std::env::set_var("JOONS_HOSTNAME", "TEST-HOST");
        }
        let v = run("phone.list", &[], false).await.unwrap();
        unsafe {
            std::env::remove_var("ANDROID_ADB_SERVER_PORT");
            std::env::remove_var("JOONS_PHONE_ADB_CMD");
            std::env::remove_var("JOONS_HOSTNAME");
        }
        assert_eq!(v["status"], "adb_server_not_running");
        assert_eq!(v["ok"], false);
        assert_eq!(v["adb_server"]["running"], false);
        assert_eq!(v["adb_server"]["started_by_this_call"], false);
        assert_eq!(v["host"]["hostname"], "TEST-HOST");
        assert_eq!(v["stdout"], "");
        assert!(v["exit_code"].is_null());
        assert!(
            v["error"]
                .as_str()
                .unwrap()
                .contains("Device state is unknown")
        );
        assert!(
            v["adb_server"]["note"]
                .as_str()
                .unwrap()
                .contains("The local connection was refused.")
        );
    }

    #[test]
    fn screenshot_png_is_base64_not_lossy_text() {
        use base64::Engine;
        let png: &[u8] = b"\x89PNG\r\n\x1a\n\x00\xff\xfe binary\x00\x00\x00\x00IEND\xaeB`\x82";
        assert!(screenshot_image(b"\x89PNG\r\n\x1a\n\x00\xff").is_none());
        let image = screenshot_image(png).unwrap();
        assert_eq!(image["mime_type"], "image/png");
        assert_eq!(image["bytes"], png.len());
        let decoded = base64::engine::general_purpose::STANDARD
            .decode(image["data_base64"].as_str().unwrap())
            .unwrap();
        assert_eq!(decoded, png);
        assert!(screenshot_image(b"error: no devices").is_none());
        assert!(screenshot_image(b"").is_none());
    }

    #[tokio::test]
    async fn missing_program_errors_by_name() {
        let _guard = ENV_LOCK.lock().await;
        unsafe { std::env::set_var("JOONS_PHONE_ADB_CMD", "joons-phone-no-such-program-xyz") };
        let err = run("phone.list", &[], true).await.unwrap_err();
        unsafe { std::env::remove_var("JOONS_PHONE_ADB_CMD") };
        assert!(err.to_string().contains("adb"));
    }

    #[tokio::test]
    async fn probe_adb_server_distinguishes_timeout_from_refused() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let _hold = tokio::spawn(async move {
            let Ok((_sock, _)) = listener.accept().await else {
                return;
            };
            tokio::time::sleep(Duration::from_millis(800)).await;
        });
        assert_eq!(
            probe_adb_server_with_timeout(port, Duration::from_millis(200)).await,
            AdbServerProbe::UnknownTimeout
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn status_passes_serial_selector_and_guides_when_multiple_devices() {
        use std::os::unix::fs::PermissionsExt;
        let _guard = ENV_LOCK.lock().await;
        let dir = tempfile::tempdir().unwrap();
        let fake_adb = dir.path().join("fake-adb.sh");
        std::fs::write(
            &fake_adb,
            "#!/bin/sh\nif [ \"$1\" = \"-s\" ]; then\n  echo \"DEVICE=$2 ARGS=$3 $4 $5\"\n  exit 0\nfi\necho \"adb: more than one device/emulator\" >&2\nexit 1\n",
        )
        .unwrap();
        let mut perms = std::fs::metadata(&fake_adb).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&fake_adb, perms).unwrap();

        let prev = std::env::var_os("JOONS_PHONE_ADB_CMD");
        unsafe { std::env::set_var("JOONS_PHONE_ADB_CMD", &fake_adb) };

        let dev_a = run_with_serial("phone.status", &[], true, Some("emulator-5554"))
            .await
            .unwrap();
        assert_eq!(dev_a["status"], "ok");
        assert_eq!(dev_a["serial"], "emulator-5554");
        assert!(
            dev_a["stdout"]
                .as_str()
                .unwrap()
                .contains("DEVICE=emulator-5554 ARGS=shell dumpsys battery")
        );

        let dev_b = run_with_serial("phone.status", &[], true, Some("R3CN123456"))
            .await
            .unwrap();
        assert_eq!(dev_b["status"], "ok");
        assert_eq!(dev_b["serial"], "R3CN123456");
        assert!(
            dev_b["stdout"]
                .as_str()
                .unwrap()
                .contains("DEVICE=R3CN123456 ARGS=shell dumpsys battery")
        );

        let multi = run_with_serial("phone.status", &[], true, None)
            .await
            .unwrap();
        assert_eq!(multi["status"], "error");
        assert_eq!(multi["ok"], false);
        assert_eq!(multi["error_code"], "EXIT_NONZERO");
        assert_eq!(multi["device_selection_required"], true);
        assert!(
            multi["selection_hint"]
                .as_str()
                .unwrap()
                .contains("phone.list")
        );

        match prev {
            Some(v) => unsafe { std::env::set_var("JOONS_PHONE_ADB_CMD", v) },
            None => unsafe { std::env::remove_var("JOONS_PHONE_ADB_CMD") },
        }
    }

    #[test]
    fn maestro_wait_is_bounded_below_a_thirty_second_client() {
        assert_eq!(wait_limit_secs("phone.maestro"), 20);
        assert_eq!(wait_limit_secs("phone.appium"), 60);
        assert!(
            program("phone.maestro")
                .unwrap()
                .description
                .contains("20 seconds")
        );
        assert!(
            program("phone.artemis")
                .unwrap()
                .description
                .contains("NOT_CONFIGURED")
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn maestro_timeout_returns_original_error() {
        use std::os::unix::fs::PermissionsExt;
        let _guard = ENV_LOCK.lock().await;
        let dir = tempfile::tempdir().unwrap();
        let hang = dir.path().join("hang-maestro.sh");
        std::fs::write(&hang, "#!/bin/sh\nsleep 25\n").unwrap();
        let mut perms = std::fs::metadata(&hang).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&hang, perms).unwrap();
        let prev = std::env::var_os("JOONS_PHONE_MAESTRO_CMD");
        unsafe { std::env::set_var("JOONS_PHONE_MAESTRO_CMD", &hang) };
        let started = std::time::Instant::now();
        let err = run("phone.maestro", &["--help".into()], true)
            .await
            .unwrap_err();
        match prev {
            Some(v) => unsafe { std::env::set_var("JOONS_PHONE_MAESTRO_CMD", v) },
            None => unsafe { std::env::remove_var("JOONS_PHONE_MAESTRO_CMD") },
        }
        assert!(started.elapsed() < Duration::from_secs(24), "{err}");
        assert!(err.to_string().contains("timed out after 20s"), "{err}");
    }
}

fn has_pull_destination(args: &[String]) -> bool {
    let mut rest = args;
    while let Some((flag, tail)) = rest.split_first() {
        match flag.as_str() {
            "-a" | "-Z" => rest = tail,
            "-z" if !tail.is_empty() => rest = &tail[1..],
            "--" => {
                rest = tail;
                break;
            }
            v if v.starts_with('-') => return false,
            _ => break,
        }
    }
    rest.len() >= 2
        && rest
            .iter()
            .all(|s| !s.trim().is_empty() && !s.starts_with('-'))
}
#[test]
fn pull_requires_both_paths_after_options() {
    for (args, ok) in [
        (vec!["remote"], false),
        (vec!["-a", "remote"], false),
        (vec!["-z", "any", "remote"], false),
        (vec!["remote", " "], false),
        (vec!["remote", "local"], true),
        (vec!["-a", "-z", "any", "remote", "my local"], true),
    ] {
        assert_eq!(
            has_pull_destination(&args.into_iter().map(String::from).collect::<Vec<_>>()),
            ok
        );
    }
}
