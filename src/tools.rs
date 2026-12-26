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
        description: "List Android devices connected to this host (adb devices -l). The result names the executing host. status='ok' means the adb devices command succeeded, not that a phone is connected or fully booted (0 devices, offline, or unauthorized entries still exit 0; inspect stdout and device_summary). Does not start the adb server: if it is not already running, returns status adb_server_not_running unless confirm=true.",
        read_only: true,
        fixed_args: &["devices", "-l"],
    },
    Program {
        tool: "phone.status",
        name: "adb (status)",
        command: "adb",
        env_key: "JOONS_PHONE_ADB_CMD",
        description: "Phone battery/status on this host via adb shell dumpsys battery. Pass optional serial (from phone.list) to target a specific device when multiple phones are connected. The result names the executing host. Does not start the adb server unless confirm=true. Raw Android units: temperature is tenths of C, voltage is mV, Charge counter is uAh. If the output indicates frozen/stopped updates, numeric fields are not verified live readings.",
        read_only: true,
        fixed_args: &["shell", "dumpsys", "battery"],
    },
    Program {
        tool: "phone.screenshot",
        name: "adb (screenshot)",
        command: "adb",
        env_key: "JOONS_PHONE_ADB_CMD",
        description: "Capture phone screen on this host via adb exec-out screencap. Returns the PNG as MCP image content plus metadata by default (pass include_base64_in_json=true for legacy JSON base64). Pass optional serial (from phone.list) when multiple phones are connected. The result names the executing host. Does not start the adb server unless confirm=true.",
        read_only: true,
        fixed_args: &["exec-out", "screencap", "-p"],
    },
    Program {
        tool: "phone.tap",
        name: "adb (tap)",
        command: "adb",
        env_key: "JOONS_PHONE_ADB_CMD",
        description: "Tap coordinates on the default display of a single connected phone: args x y. Approval required.",
        read_only: false,
        fixed_args: &["shell", "input", "tap"],
    },
    Program {
        tool: "phone.swipe",
        name: "adb (swipe)",
        command: "adb",
        env_key: "JOONS_PHONE_ADB_CMD",
        description: "Swipe on the default display of a single connected phone: args x1 y1 x2 y2 [ms]. Approval required.",
        read_only: false,
        fixed_args: &["shell", "input", "swipe"],
    },
    Program {
        tool: "phone.type",
        name: "adb (type)",
        command: "adb",
        env_key: "JOONS_PHONE_ADB_CMD",
        description: "Type text via raw ADB input text (ASCII/shell-escaped key input; non-ASCII may be dropped). Args: text. Approval required.",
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
        description: "Pull file from phone via adb pull onto the selected target PC (pass explicit remote and local destination paths). Approval required.",
        read_only: false,
        fixed_args: &["pull"],
    },
    Program {
        tool: "phone.scrcpy",
        name: "scrcpy",
        command: "scrcpy",
        env_key: "JOONS_PHONE_SCRCPY_CMD",
        description: "Mirror/control phone screen with scrcpy GUI window on the selected target PC (does not stream video over MCP). Approval required.",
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

/// Parse `adb devices -l` output into state counts without altering raw stdout.
pub fn summarize_adb_devices(stdout: &str) -> Value {
    let mut total = 0usize;
    let mut online = 0usize;
    let mut offline = 0usize;
    let mut unauthorized = 0usize;
    let mut other = 0usize;
    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty()
            || trimmed.starts_with("List of devices attached")
            || trimmed.starts_with('*')
        {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let Some(_serial) = parts.next() else {
            continue;
        };
        let state = parts.next().unwrap_or("");
        total += 1;
        match state {
            "device" => online += 1,
            "offline" => offline += 1,
            "unauthorized" => unauthorized += 1,
            _ => other += 1,
        }
    }
    json!({
        "total": total,
        "online": online,
        "offline": offline,
        "unauthorized": unauthorized,
        "other": other,
        "command_status_note": "status='ok' means the adb devices command succeeded; it does not mean a phone is connected or fully booted."
    })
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
fn parse_adb_socket_port(socket_env: Option<&str>) -> Option<u16> {
    let rest = socket_env.and_then(|v| v.trim().strip_prefix("tcp:"))?;
    let (_, p) = rest.rsplit_once(':')?;
    let port = p.parse::<u16>().ok()?;
    (port != 0).then_some(port)
}

fn adb_server_port_from(port_env: Option<&str>, socket_env: Option<&str>) -> u16 {
    // Match upstream ADB CLI precedence: ADB_SERVER_SOCKET takes precedence over ANDROID_ADB_SERVER_PORT.
    if let Some(p) = parse_adb_socket_port(socket_env) {
        return p;
    }
    if let Some(p) = port_env.and_then(|v| v.trim().parse::<u16>().ok())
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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AdbServerProbe {
    Running,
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
        if &buf == b"OKAY" {
            AdbServerProbe::Running
        } else {
            AdbServerProbe::UnknownError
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
    if tool == "phone.file_pull" && !has_pull_destination(args) {
        return Err(PhoneError::InvalidArgument(
            "adb pull requires a remote source and explicit local destination".into(),
        ));
    }
    let command = std::env::var(p.env_key).unwrap_or_else(|_| p.command.to_string());
    let is_adb = p.command == "adb";
    let port = adb_server_port();
    let server_before = if is_adb && p.read_only && !confirm {
        Some(probe_adb_server(port).await)
    } else {
        None
    };
    // Read-only adb tools must not start the adb daemon as a side
    // effect. Distinguish confirmed connection-refused (not running) from
    // timeout/unknown probe outcomes; confirm=true (user approval) opts in
    // to letting adb start its server.
    if is_adb && p.read_only && !confirm {
        match server_before {
            Some(AdbServerProbe::NotRunning) => {
                return Ok(json!({
                    "schema_version": crate::SCHEMA_VERSION, "tool": p.tool, "program": p.name,
                    "command": command, "fixed_args": p.fixed_args, "args": args,
                    "host": host_info(),
                    "status": "adb_server_not_running",
                    "adb_server": {
                        "running": false,
                        "probe_state": "connection_refused",
                        "started_by_this_call": false,
                        "address": format!("127.0.0.1:{port}"),
                        "note": "No adb server is running on this host, so adb was not invoked and no daemon was started. This is not a 0-device result. Pass confirm=true after user approval to let adb start its server, or start it on this host first.",
                    },
                    "exit_code": null, "stdout": "", "stderr": "",
                }));
            }
            Some(AdbServerProbe::UnknownTimeout) | Some(AdbServerProbe::UnknownError) => {
                let probe_state = if server_before == Some(AdbServerProbe::UnknownTimeout) {
                    "timeout"
                } else {
                    "probe_error"
                };
                return Ok(json!({
                    "schema_version": crate::SCHEMA_VERSION, "tool": p.tool, "program": p.name,
                    "command": command, "fixed_args": p.fixed_args, "args": args,
                    "host": host_info(),
                    "status": "adb_server_unknown",
                    "adb_server": {
                        "running": null,
                        "probe_state": probe_state,
                        "started_by_this_call": false,
                        "address": format!("127.0.0.1:{port}"),
                        "note": "Could not confirm whether an adb server is running (probe timed out or returned an unexpected error), so adb was not invoked and no daemon was started. This is not a confirmed not-running or 0-device result.",
                    },
                    "exit_code": null, "stdout": "", "stderr": "",
                }));
            }
            Some(AdbServerProbe::Running) | None => {}
        }
    }
    let mut cmd = background_async(&command);
    cmd.kill_on_drop(true);
    if let Some(s) = applied_serial {
        cmd.args(["-s", s]);
    }
    let output = tokio::time::timeout(
        Duration::from_secs(60),
        cmd.args(p.fixed_args)
            .args(args)
            .stdin(Stdio::null())
            .output(),
    )
    .await
    .map_err(|_| {
        PhoneError::Io(std::io::Error::new(
            std::io::ErrorKind::TimedOut,
            format!("{} timed out after 60s", p.name),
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
    let mut result = json!({"schema_version": crate::SCHEMA_VERSION, "tool": p.tool, "program": p.name,
        "command": command, "fixed_args": p.fixed_args, "args": args,
        "host": host_info(),
        "status": if output.status.success() { "ok" } else { "error" },
        "exit_code": output.status.code(),
        "stdout": if image.is_some() { String::new() } else { String::from_utf8_lossy(&output.stdout).into_owned() },
        "stderr": String::from_utf8_lossy(&output.stderr)});
    if p.tool == "phone.list" && output.status.success() {
        let stdout_text = result["stdout"].as_str().unwrap_or("");
        result["device_summary"] = summarize_adb_devices(stdout_text);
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
    if let Some(before) = server_before {
        let running_before = match before {
            AdbServerProbe::Running => json!(true),
            AdbServerProbe::NotRunning => json!(false),
            AdbServerProbe::UnknownTimeout | AdbServerProbe::UnknownError => json!(null),
        };
        let started_by_this_call = match before {
            AdbServerProbe::Running => json!(false),
            AdbServerProbe::NotRunning => json!(true),
            AdbServerProbe::UnknownTimeout | AdbServerProbe::UnknownError => json!(null),
        };
        result["adb_server"] = json!({
            "running_before_call": running_before,
            "started_by_this_call": started_by_this_call,
            "address": format!("127.0.0.1:{port}"),
        });
    } else if is_adb {
        result["adb_server"] = json!({
            "probe_state": "not_checked",
            "started_by_this_call": null,
            "address": format!("127.0.0.1:{port}"),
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
        assert_eq!(adb_server_port_from(None, None), 5037);
        assert_eq!(adb_server_port_from(Some("5038"), None), 5038);
        assert_eq!(adb_server_port_from(None, Some("tcp:localhost:5039")), 5039);
        assert_eq!(adb_server_port_from(Some("junk"), None), 5037);
        assert_eq!(
            adb_server_port_from(Some("5038"), Some("tcp:localhost:5039")),
            5039
        );
    }

    #[tokio::test]
    async fn adb_probe_detects_only_a_real_adb_server() {
        // Closed port: not running.
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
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
        assert_eq!(probe_adb_server(port).await, AdbServerProbe::Running);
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
