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
        ("phone.tap", r#"["100","200"]"#),
        ("phone.swipe", r#"["100","500","100","200","300"]"#),
        ("phone.scrcpy", "--serial"),
        ("phone.maestro", "60 seconds"),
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
    let bounds = match p.tool {
        "phone.tap" => Some((2, Some(2))),
        "phone.swipe" => Some((4, Some(5))),
        "phone.type" => Some((1, Some(1))),
        "phone.app_launch" | "phone.file_pull" => Some((2, None)),
        "phone.app_install" => Some((1, None)),
        _ => None,
    };
    if let Some((min_items, max_items)) = bounds {
        value["required"] = json!(["args"]);
        value["properties"]["args"]["minItems"] = json!(min_items);
        if let Some(max) = max_items {
            value["properties"]["args"]["maxItems"] = json!(max);
        }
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
        let value = tools::run_with_serial(request.name.as_ref(), &argv, confirm, serial)
            .await
            .map_err(map_err)?;
        Ok(build_call_tool_result(value, include_base64_in_json).into())
    }
}

pub async fn serve_stdio() -> Result<(), Box<dyn std::error::Error>> {
    let server = PhoneServer;
    server.serve(stdio()).await?.waiting().await?;
    Ok(())
}

fn build_call_tool_result(mut value: Value, include_base64_in_json: bool) -> CallToolResult {
    let failed = value.get("ok") == Some(&Value::Bool(false))
        || value
            .get("exit_code")
            .is_some_and(|code| !code.is_null() && code.as_i64() != Some(0));
    let image_data = if failed {
        if let Some(obj) = value.as_object_mut() {
            obj.remove("image");
        }
        None
    } else {
        value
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
            })
    };
    let mut result = if failed {
        CallToolResult::structured_error(value)
    } else {
        CallToolResult::structured(value)
    };
    if let Some(data) = image_data {
        result.content.push(ContentBlock::image(data, "image/png"));
    }
    result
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
    fn failed_result_sets_is_error_and_omits_image() {
        let payload = json!({
            "tool": "phone.screenshot",
            "ok": false,
            "status": "error",
            "exit_code": 7,
            "image": {
                "mime_type": "image/png",
                "bytes": 20,
                "data_base64": "AAAA"
            }
        });
        let res = build_call_tool_result(payload, false);
        assert_eq!(res.is_error, Some(true));
        let structured = res.structured_content.unwrap();
        assert!(structured.get("image").is_none());
        assert!(res.content.iter().all(|c| c.as_image().is_none()));
    }

    #[test]
    fn nonzero_exit_without_ok_false_sets_is_error() {
        let payload = json!({
            "tool": "phone.tap",
            "exit_code": 1,
            "stderr": "device offline"
        });
        let res = build_call_tool_result(payload, false);
        assert_eq!(res.is_error, Some(true));
    }

    #[test]
    fn schema_bounds_match_module_and_contract() {
        let manifest: Value = serde_json::from_str(include_str!("../module.json")).unwrap();
        let contract: Value = serde_json::from_str(include_str!("../phone.contract.json")).unwrap();
        let expected = [
            ("phone.tap", 2, Some(2)),
            ("phone.swipe", 4, Some(5)),
            ("phone.type", 1, Some(1)),
            ("phone.app_launch", 2, None),
            ("phone.file_pull", 2, None),
            ("phone.app_install", 1, None),
        ];
        for (tool, min_items, max_items) in expected {
            let p = tools::program(tool).unwrap();
            let s = schema(p);
            assert_eq!(s["required"], json!(["args"]), "{tool} schema required");
            assert_eq!(s["properties"]["args"]["minItems"], min_items, "{tool} min");
            assert_eq!(
                s["properties"]["args"].get("maxItems").and_then(Value::as_u64),
                max_items,
                "{tool} max"
            );

            let m = manifest["tools"]
                .as_array()
                .unwrap()
                .iter()
                .find(|t| t["id"] == tool)
                .unwrap();
            let ms = &m["input_schema"];
            assert_eq!(ms["required"], json!(["args"]), "{tool} manifest required");
            assert_eq!(ms["properties"]["args"]["minItems"], min_items, "{tool} manifest min");
            assert_eq!(
                ms["properties"]["args"].get("maxItems").and_then(Value::as_u64),
                max_items,
                "{tool} manifest max"
            );

            let c = contract["contracts"]
                .as_array()
                .unwrap()
                .iter()
                .find(|t| t["tool"] == tool)
                .unwrap();
            let cs = &c["schema"];
            assert_eq!(cs["required"], json!(["args"]), "{tool} contract required");
            assert_eq!(cs["properties"]["args"]["minItems"], min_items, "{tool} contract min");
            assert_eq!(
                cs["properties"]["args"].get("maxItems").and_then(Value::as_u64),
                max_items,
                "{tool} contract max"
            );
        }
    }
}
