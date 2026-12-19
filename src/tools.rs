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
        description: "List Android devices connected to this host (adb devices -l). The result names the executing host. Does not start the adb server: if it is not already running, returns status adb_server_not_running unless confirm=true.",
        read_only: true,
        fixed_args: &["devices", "-l"],
    },
    Program {
        tool: "phone.status",
        name: "adb (status)",
        command: "adb",
        env_key: "JOONS_PHONE_ADB_CMD",
        description: "Phone battery/status on this host via adb shell dumpsys battery. The result names the executing host. Does not start the adb server unless confirm=true.",
        read_only: true,
        fixed_args: &["shell", "dumpsys", "battery"],
    },
    Program {
        tool: "phone.screenshot",
        name: "adb (screenshot)",
        command: "adb",
        env_key: "JOONS_PHONE_ADB_CMD",
        description: "Capture phone screen on this host via adb exec-out screencap. Returns the PNG as MCP image content and image.data_base64 (never lossy text). The result names the executing host. Does not start the adb server unless confirm=true.",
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

pub fn host_info() -> Value {
    json!({
        "hostname": hostname_from(|k| std::env::var(k).ok()),
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
    })
}

/// adb server port: $ANDROID_ADB_SERVER_PORT, else $ADB_SERVER_SOCKET
/// (tcp:HOST:PORT), else the adb default 5037.
fn adb_server_port_from(port_env: Option<&str>, socket_env: Option<&str>) -> u16 {
    if let Some(p) = port_env.and_then(|v| v.trim().parse::<u16>().ok())
        && p != 0
    {
        return p;
    }
    if let Some(rest) = socket_env.and_then(|v| v.trim().strip_prefix("tcp:"))
        && let Some((_, p)) = rest.rsplit_once(':')
        && let Ok(p) = p.parse::<u16>()
        && p != 0
    {
        return p;
    }
    5037
}

fn adb_server_port() -> u16 {
    adb_server_port_from(
        std::env::var("ANDROID_ADB_SERVER_PORT").ok().as_deref(),
        std::env::var("ADB_SERVER_SOCKET").ok().as_deref(),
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
async fn adb_server_running(port: u16) -> bool {
    let probe = async {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).await.ok()?;
        stream.write_all(b"000Chost:version").await.ok()?;
        let mut buf = [0u8; 4];
        stream.read_exact(&mut buf).await.ok()?;
        Some(&buf == b"OKAY")
    };
    tokio::time::timeout(Duration::from_millis(500), probe)
        .await
        .ok()
        .flatten()
        .unwrap_or(false)
}

/// PNG stdout must never go through lossy UTF-8: return it base64
/// (external `base64` crate) so MCP can carry it as image content.
fn screenshot_image(stdout: &[u8]) -> Option<Value> {
    use base64::Engine;
    if !stdout.starts_with(b"\x89PNG\r\n\x1a\n") {
        return None;
    }
    Some(json!({
        "mime_type": "image/png",
        "bytes": stdout.len(),
        "data_base64": base64::engine::general_purpose::STANDARD.encode(stdout),
    }))
}

pub async fn run(tool: &str, args: &[String], confirm: bool) -> Result<Value, PhoneError> {
    let p = program(tool).ok_or_else(|| PhoneError::UnknownTool(tool.to_string()))?;
    if !p.read_only && !confirm {
        return Err(PhoneError::ApprovalRequired(p.name.to_string()));
    }
    let command = std::env::var(p.env_key).unwrap_or_else(|_| p.command.to_string());
    let is_adb = p.command == "adb";
    let port = adb_server_port();
    let server_before = if is_adb {
        Some(adb_server_running(port).await)
    } else {
        None
    };
    // Read-only adb tools must not start the adb daemon as a side
    // effect. If no server is running, say so explicitly instead of
    // reporting an empty device list; confirm=true (user approval)
    // opts in to letting adb start its server.
    if is_adb && p.read_only && !confirm && server_before == Some(false) {
        return Ok(json!({
            "schema_version": crate::SCHEMA_VERSION, "tool": p.tool, "program": p.name,
            "command": command, "fixed_args": p.fixed_args, "args": args,
            "host": host_info(),
            "status": "adb_server_not_running",
            "adb_server": {
                "running": false,
                "started_by_this_call": false,
                "address": format!("127.0.0.1:{port}"),
                "note": "No adb server is running on this host, so adb was not invoked and no daemon was started. This is not a 0-device result. Pass confirm=true after user approval to let adb start its server, or start it on this host first.",
            },
            "exit_code": null, "stdout": "", "stderr": "",
        }));
    }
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
    let image = if p.tool == "phone.screenshot" {
        screenshot_image(&output.stdout)
    } else {
        None
    };
    let mut result = json!({"schema_version": crate::SCHEMA_VERSION, "tool": p.tool, "program": p.name,
        "command": command, "fixed_args": p.fixed_args, "args": args,
        "host": host_info(),
        "status": if output.status.success() { "ok" } else { "error" },
        "exit_code": output.status.code(),
        "stdout": if image.is_some() { String::new() } else { String::from_utf8_lossy(&output.stdout).into_owned() },
        "stderr": String::from_utf8_lossy(&output.stderr)});
    if let Some(image) = image {
        result["image"] = image;
    }
    if let Some(before) = server_before {
        result["adb_server"] = json!({
            "running_before_call": before,
            "started_by_this_call": !before,
            "address": format!("127.0.0.1:{port}"),
        });
    }
    Ok(result)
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
        assert_eq!(adb_server_port_from(None, None), 5037);
        assert_eq!(adb_server_port_from(Some("5038"), None), 5038);
        assert_eq!(adb_server_port_from(None, Some("tcp:localhost:5039")), 5039);
        assert_eq!(adb_server_port_from(Some("junk"), None), 5037);
    }

    #[tokio::test]
    async fn adb_probe_detects_only_a_real_adb_server() {
        // Closed port: not running.
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        assert!(!adb_server_running(port).await);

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
        assert!(adb_server_running(port).await);
    }

    #[tokio::test]
    async fn mutating_tool_requires_approval() {
        let err = run("phone.tap", &[], false).await.unwrap_err();
        assert!(err.to_string().contains("APPROVAL_REQUIRED"));
    }

    #[tokio::test]
    async fn read_only_list_does_not_start_adb_server() {
        let _guard = ENV_LOCK.lock().await;
        // Point at a closed port and an existing executable: if adb
        // were invoked, the result would not be adb_server_not_running.
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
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
        assert_eq!(v["adb_server"]["running"], false);
        assert_eq!(v["adb_server"]["started_by_this_call"], false);
        assert_eq!(v["host"]["hostname"], "TEST-HOST");
        assert_eq!(v["stdout"], "");
        assert!(v["exit_code"].is_null());
    }

    #[test]
    fn screenshot_png_is_base64_not_lossy_text() {
        use base64::Engine;
        let png: &[u8] = b"\x89PNG\r\n\x1a\n\x00\xff\xfe binary";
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
}
