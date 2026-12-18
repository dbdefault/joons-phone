use serde_json::{Value, json};
use std::process::Stdio;
use thiserror::Error;
use tokio::process::Command;
#[derive(Debug, Error)]
pub enum PhoneError {
    #[error("APPROVAL_REQUIRED: {0} changes state; pass confirm=true after user approval")]
    ApprovalRequired(String),
    #[error("{0} is not installed or not on PATH (set {1} to its path)")]
    NotInstalled(String, String),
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
pub const PROGRAMS: &[Program] = &[
    Program {
        tool: "phone.list",
        name: "adb (list)",
        command: "adb",
        env_key: "JOONS_PHONE_ADB_CMD",
        description: "List connected Android devices (adb devices).",
        read_only: true,
        fixed_args: &["devices", "-l"],
    },
    Program {
        tool: "phone.status",
        name: "adb (status)",
        command: "adb",
        env_key: "JOONS_PHONE_ADB_CMD",
        description: "Phone battery/status via adb shell dumpsys battery.",
        read_only: true,
        fixed_args: &["shell", "dumpsys", "battery"],
    },
    Program {
        tool: "phone.screenshot",
        name: "adb (screenshot)",
        command: "adb",
        env_key: "JOONS_PHONE_ADB_CMD",
        description: "Capture phone screen via adb exec-out screencap.",
        read_only: true,
        fixed_args: &["exec-out", "screencap", "-p"],
    },
    Program {
        tool: "phone.tap",
        name: "adb (tap)",
        command: "adb",
        env_key: "JOONS_PHONE_ADB_CMD",
        description: "Tap coordinates: args x y. Approval required.",
        read_only: false,
        fixed_args: &["shell", "input", "tap"],
    },
    Program {
        tool: "phone.swipe",
        name: "adb (swipe)",
        command: "adb",
        env_key: "JOONS_PHONE_ADB_CMD",
        description: "Swipe: args x1 y1 x2 y2 [ms]. Approval required.",
        read_only: false,
        fixed_args: &["shell", "input", "swipe"],
    },
    Program {
        tool: "phone.type",
        name: "adb (type)",
        command: "adb",
        env_key: "JOONS_PHONE_ADB_CMD",
        description: "Type text: args text. Approval required.",
        read_only: false,
        fixed_args: &["shell", "input", "text"],
    },
    Program {
        tool: "phone.app_launch",
        name: "adb (app launch)",
        command: "adb",
        env_key: "JOONS_PHONE_ADB_CMD",
        description: "Launch app package via adb monkey. Approval required.",
        read_only: false,
        fixed_args: &["shell", "monkey", "-p"],
    },
    Program {
        tool: "phone.app_install",
        name: "adb (app install)",
        command: "adb",
        env_key: "JOONS_PHONE_ADB_CMD",
        description: "Install APK via adb install. Approval required.",
        read_only: false,
        fixed_args: &["install"],
    },
    Program {
        tool: "phone.file_push",
        name: "adb (file push)",
        command: "adb",
        env_key: "JOONS_PHONE_ADB_CMD",
        description: "Push file to phone via adb push. Approval required.",
        read_only: false,
        fixed_args: &["push"],
    },
    Program {
        tool: "phone.file_pull",
        name: "adb (file pull)",
        command: "adb",
        env_key: "JOONS_PHONE_ADB_CMD",
        description: "Pull file from phone via adb pull. Approval required.",
        read_only: false,
        fixed_args: &["pull"],
    },
    Program {
        tool: "phone.scrcpy",
        name: "scrcpy",
        command: "scrcpy",
        env_key: "JOONS_PHONE_SCRCPY_CMD",
        description: "Mirror/control phone screen with scrcpy. Approval required.",
        read_only: false,
        fixed_args: &[],
    },
    Program {
        tool: "phone.maestro",
        name: "Maestro",
        command: "maestro",
        env_key: "JOONS_PHONE_MAESTRO_CMD",
        description: "Mobile UI automation with Maestro. Approval required.",
        read_only: false,
        fixed_args: &[],
    },
    Program {
        tool: "phone.appium",
        name: "Appium",
        command: "appium",
        env_key: "JOONS_PHONE_APPIUM_CMD",
        description: "Mobile app automation server Appium. Approval required.",
        read_only: false,
        fixed_args: &[],
    },
    Program {
        tool: "phone.mobile_mcp",
        name: "Mobile MCP",
        command: "mobile-mcp",
        env_key: "JOONS_PHONE_MOBILE_MCP_CMD",
        description: "Mobile MCP (mobile-next) device control. Approval required.",
        read_only: false,
        fixed_args: &[],
    },
    Program {
        tool: "phone.artemis",
        name: "ARTEMIS",
        command: "artemis",
        env_key: "JOONS_PHONE_ARTEMIS_CMD",
        description: "Google ARTEMIS / JOONS phone app registry bridge. Approval required.",
        read_only: false,
        fixed_args: &[],
    },
];
pub fn program(tool: &str) -> Option<&'static Program> {
    PROGRAMS.iter().find(|p| p.tool == tool)
}
pub async fn run(tool: &str, args: &[String], confirm: bool) -> Result<Value, PhoneError> {
    let p = program(tool).ok_or_else(|| PhoneError::UnknownTool(tool.to_string()))?;
    if !p.read_only && !confirm {
        return Err(PhoneError::ApprovalRequired(p.name.to_string()));
    }
    let command = std::env::var(p.env_key).unwrap_or_else(|_| p.command.to_string());
    let output = Command::new(&command)
        .args(p.fixed_args)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .await
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                PhoneError::NotInstalled(p.name.to_string(), p.env_key.to_string())
            } else {
                PhoneError::Io(e)
            }
        })?;
    Ok(
        json!({"schema_version": crate::SCHEMA_VERSION, "tool": p.tool, "program": p.name,
        "command": command, "fixed_args": p.fixed_args, "args": args,
        "exit_code": output.status.code(),
        "stdout": String::from_utf8_lossy(&output.stdout),
        "stderr": String::from_utf8_lossy(&output.stderr)}),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn catalog_covers_all_programs() {
        assert_eq!(PROGRAMS.len(), 15);
        assert!(program("phone.list").is_some());
        assert!(program("phone.mobile_mcp").is_some());
    }
    #[tokio::test]
    async fn mutating_tool_requires_approval() {
        let err = run("phone.tap", &[], false).await.unwrap_err();
        assert!(err.to_string().contains("APPROVAL_REQUIRED"));
    }
    #[tokio::test]
    async fn missing_program_errors_by_name() {
        unsafe { std::env::set_var("JOONS_PHONE_ADB_CMD", "joons-phone-no-such-program-xyz") };
        let err = run("phone.list", &[], false).await.unwrap_err();
        assert!(err.to_string().contains("adb"));
    }
}
