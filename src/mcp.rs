use std::sync::Arc;

use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, ErrorData,
    Implementation, ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig,
    Tool, ToolAnnotations,
};
use rmcp::service::{RequestContext, RoleServer};
use rmcp::{ServerHandler, ServiceExt, transport::stdio};
use serde_json::{Map, Value, json};

use crate::tools::{self, PROGRAMS, PhoneError, Program};
use crate::{MODULE, REVISION};

fn supports_argument(p: &Program, key: &str) -> bool {
    match key {
        "args" | "confirm" => true,
        "serial" => p.supports_serial(),
        "include_base64_in_json" => p.tool == "phone.screenshot",
        _ => false,
    }
}

#[test]
fn commands_document_argument_types_and_execution_limits() {
    for (tool, hint) in [
        ("phone.list", "readOnlyHint"),
        ("phone.status", "readOnlyHint"),
        ("phone.screenshot", "readOnlyHint"),
        ("phone.tap", r#"["100","200"]"#),
        ("phone.swipe", r#"["100","500","100","200","300"]"#),
        ("phone.file_push", "target_pc"),
        (
            "phone.file_push",
            r#"["report.txt","/sdcard/Download/report.txt"]"#,
        ),
        ("phone.file_push", "Approval required"),
        ("phone.scrcpy", "--serial"),
        ("phone.maestro", "20 seconds"),
        ("phone.maestro", "NOT_CONFIGURED"),
        ("phone.artemis", "JOONS-TOKYO"),
        ("phone.appium", "persistent"),
        ("phone.mobile_mcp", "stdin"),
    ] {
        assert!(
            tools::program(tool).unwrap().description.contains(hint),
            "{tool}"
        );
    }
}

#[test]
fn supported_arguments_match_every_advertised_schema() {
    for p in PROGRAMS {
        let input = schema(p);
        let props = input["properties"].as_object().unwrap();
        for key in [
            "args",
            "confirm",
            "serial",
            "include_base64_in_json",
            "unknown",
        ] {
            assert_eq!(
                supports_argument(p, key),
                props.contains_key(key),
                "{} {key}",
                p.tool
            );
        }
        assert!(props.keys().all(|key| supports_argument(p, key)));
    }
}

fn schema(p: &Program) -> Arc<Map<String, Value>> {
    let mut value = json!({
        "type": "object",
        "properties": {
            "args": {"type": "array", "items": {"type": "string"}, "description": "Arguments passed to the pure program, one by one"},
            "serial": {"type": "string", "description": "Optional ADB device serial selector (from phone.list) passed as adb -s <serial> before the subcommand"},
            "include_base64_in_json": {"type": "boolean", "description": "Optional legacy compatibility flag for phone.screenshot: include image.data_base64 in structured JSON in addition to MCP image content (default false)"},
            "confirm": {"type": "boolean", "description": "User approval for state-changing tools; read-only adb commands need explicit consent for a possible server start or restart. Without consent, only the local server is probed"}
        },
        "additionalProperties": false,
    });
    let properties = value["properties"].as_object_mut().unwrap();
    if !p.supports_serial() {
        properties.remove("serial");
    }
    if p.tool != "phone.screenshot" {
        properties.remove("include_base64_in_json");
    }
    if p.tool == "phone.app_install" {
        value["required"] = json!(["args"]);
        value["properties"]["args"]["minItems"] = json!(1);
    }
    Arc::new(value.as_object().unwrap().clone())
}

fn probe_response(tool: &str) -> Option<Value> {
    // Isolated contract probe: never touch live programs or files.
    if std::env::var("JOONS_CONTRACT_PROBE").as_deref() == Ok("1") {
        Some(json!({"ok": true, "probe": true, "tool": tool,
            "host": tools::host_info(),
            "note": "isolated contract probe; no live program executed"}))
    } else {
        None
    }
}

fn annotations(read_only: bool) -> ToolAnnotations {
    ToolAnnotations::new()
        .read_only(read_only)
        .destructive(!read_only)
        .idempotent(read_only)
        .open_world(true)
}

struct PhoneServer;

impl PhoneServer {
    fn tools(&self) -> Vec<Tool> {
        PROGRAMS
            .iter()
            .map(|p| {
                Tool::new(p.tool, p.description, schema(p))
                    .with_annotations(annotations(p.read_only))
            })
            .collect()
    }
}

fn map_err(e: PhoneError) -> ErrorData {
    let data = Some(json!({
        "host": tools::host_info(),
    }));
    match e {
        PhoneError::ApprovalRequired(_)
        | PhoneError::UnknownTool(_)
        | PhoneError::InvalidArgument(_) => ErrorData::invalid_params(e.to_string(), data),
        other => ErrorData::internal_error(other.to_string(), data),
    }
}

impl ServerHandler for PhoneServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("joons-phone", REVISION).with_title(MODULE))
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult::with_all_items(self.tools()))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let p = tools::program(request.name.as_ref())
            .ok_or_else(|| map_err(PhoneError::UnknownTool(request.name.to_string())))?;
        let args = request.arguments.unwrap_or_default();
        for key in args.keys() {
            if !supports_argument(p, key) {
                return Err(ErrorData::invalid_params(
                    format!("{key} is unsupported for {}", p.tool),
                    None,
                ));
            }
        }
        let argv: Vec<String> = match args.get("args") {
            None => Vec::new(),
            Some(Value::Array(a)) => a
                .iter()
                .map(|v| {
                    v.as_str().map(str::to_string).ok_or_else(|| {
                        ErrorData::invalid_params("args must be an array of strings", None)
                    })
                })
                .collect::<Result<Vec<_>, _>>()?,
            Some(_) => {
                return Err(ErrorData::invalid_params(
                    "args must be an array of strings",
                    None,
                ));
            }
        };
        let serial = args
            .get("serial")
            .map(|v| {
                v.as_str()
                    .ok_or_else(|| ErrorData::invalid_params("serial must be a string", None))
            })
            .transpose()?;
        let serial = p.validated_serial(serial).map_err(map_err)?;
        let boolean = |key: &str| match args.get(key) {
            None => Ok(false),
            Some(value) => value
                .as_bool()
                .ok_or_else(|| ErrorData::invalid_params(format!("{key} must be a boolean"), None)),
        };
        let include_base64_in_json = boolean("include_base64_in_json")?;
        let confirm = boolean("confirm")?;
        if p.read_only
            && let Some(probe) = probe_response(request.name.as_ref())
        {
            return Ok(CallToolResult::structured(probe).into());
        }
        let value =
            match tools::run_with_serial(request.name.as_ref(), &argv, confirm, serial).await {
                Ok(value) => value,
                Err(PhoneError::NotInstalled(name, env_key)) => {
                    let message = PhoneError::NotInstalled(name, env_key).to_string();
                    tools::failure_payload(
                        p,
                        &argv,
                        "not_configured",
                        "NOT_CONFIGURED",
                        &message,
                        json!({"configured": false}),
                    )
                }
                Err(PhoneError::Io(err)) if err.kind() == std::io::ErrorKind::TimedOut => {
                    let message = PhoneError::Io(err).to_string();
                    tools::failure_payload(p, &argv, "timeout", "TIMEOUT", &message, json!({}))
                }
                Err(other) => return Err(map_err(other)),
            };
        Ok(build_call_tool_result(value, include_base64_in_json).into())
    }
}

pub async fn serve_stdio() -> Result<(), Box<dyn std::error::Error>> {
    let server = PhoneServer;
    server.serve(stdio()).await?.waiting().await?;
    Ok(())
}

fn build_call_tool_result(mut value: Value, include_base64_in_json: bool) -> CallToolResult {
    let image_data = value
        .get_mut("image")
        .and_then(Value::as_object_mut)
        .and_then(|img| {
            let data = if include_base64_in_json {
                img.get("data_base64")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
            } else {
                img.remove("data_base64")
                    .and_then(|v| v.as_str().map(str::to_owned))
            };
            if data.is_some() {
                img.insert(
                    "delivery".to_string(),
                    json!(if include_base64_in_json {
                        "mcp_image_content_and_json"
                    } else {
                        "mcp_image_content"
                    }),
                );
            }
            data
        });
    let mut result = if result_failed(&value) {
        CallToolResult::structured_error(value)
    } else {
        CallToolResult::structured(value)
    };
    if let Some(data) = image_data {
        result.content.push(ContentBlock::image(data, "image/png"));
    }
    result
}

fn result_failed(value: &Value) -> bool {
    if value.get("probe").and_then(Value::as_bool) == Some(true) {
        return false;
    }
    if value.get("ok").and_then(Value::as_bool) == Some(false) {
        return true;
    }
    match value.get("status").and_then(Value::as_str) {
        Some("ok") | None => false,
        Some(_) => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine;

    #[test]
    fn screenshot_result_avoids_tripling_png_by_default_and_supports_legacy_compat() {
        let mut png = Vec::new();
        png.extend_from_slice(b"\x89PNG\r\n\x1a\n");
        png.extend_from_slice(&vec![0xAB; 4096]);
        png.extend_from_slice(b"\x00\x00\x00\x00IEND\xaeB`\x82");
        let b64 = base64::engine::general_purpose::STANDARD.encode(&png);
        let raw_payload = json!({
            "tool": "phone.screenshot",
            "status": "ok",
            "image": {
                "mime_type": "image/png",
                "bytes": png.len(),
                "data_base64": b64,
            }
        });

        let default_res = build_call_tool_result(raw_payload.clone(), false);
        assert_eq!(default_res.is_error, Some(false));
        let default_json = serde_json::to_string(&default_res).unwrap();
        assert_eq!(default_json.matches(&b64).count(), 1);
        let structured = default_res.structured_content.as_ref().unwrap();
        assert!(structured["image"].get("data_base64").is_none());
        assert_eq!(structured["image"]["bytes"], png.len());
        assert_eq!(structured["image"]["delivery"], "mcp_image_content");
        // Verify the single MCP image block decodes losslessly back to the exact PNG bytes
        let img_block = default_res
            .content
            .iter()
            .find_map(|c| c.as_image())
            .expect("MCP image block present");
        let decoded = base64::engine::general_purpose::STANDARD
            .decode(&img_block.data)
            .unwrap();
        assert_eq!(decoded, png);

        let compat_res = build_call_tool_result(raw_payload, true);
        let compat_json = serde_json::to_string(&compat_res).unwrap();
        assert!(compat_json.len() > default_json.len() * 2);
        let compat_structured = compat_res.structured_content.as_ref().unwrap();
        assert_eq!(compat_structured["image"]["data_base64"], b64);
        assert_eq!(
            compat_structured["image"]["delivery"],
            "mcp_image_content_and_json"
        );
    }

    #[test]
    fn map_err_attaches_structured_host_on_io_error() {
        let err = map_err(PhoneError::Io(std::io::Error::new(
            std::io::ErrorKind::TimedOut,
            "adb timed out",
        )));
        let data = err.data.expect("structured error data");
        assert!(!data["host"]["hostname"].as_str().unwrap_or("").is_empty());
    }

    #[test]
    fn unconfirmed_and_failed_results_are_mcp_errors() {
        assert!(result_failed(&json!({
            "ok": false,
            "status": "adb_server_not_running",
            "error": "The local connection was refused. No adb command was run. Device state is unknown."
        })));
        assert!(result_failed(
            &json!({"ok": false, "status": "error", "exit_code": 1})
        ));
        assert!(result_failed(&json!({
            "ok": false,
            "status": "not_configured",
            "error_code": "NOT_CONFIGURED"
        })));
        assert!(!result_failed(&json!({"ok": true, "status": "ok"})));
        assert!(!result_failed(
            &json!({"ok": true, "probe": true, "tool": "phone.list"})
        ));
        let failed = build_call_tool_result(
            json!({"ok": false, "status": "adb_server_unknown", "stdout": ""}),
            false,
        );
        assert_eq!(failed.is_error, Some(true));
    }
}
