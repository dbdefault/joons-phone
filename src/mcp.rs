use std::collections::BTreeMap;
use std::sync::Arc;

use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, ErrorData,
    Implementation, ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig,
    Tool, ToolAnnotations,
};
use rmcp::service::{RequestContext, RoleServer};
use rmcp::{ServerHandler, ServiceExt, transport::stdio};
use serde_json::{Map, Value, json};

use crate::tools::{self, PROGRAMS, PhoneError};
use crate::{MODULE, REVISION};

fn schema() -> Arc<Map<String, Value>> {
    let value = json!({
        "type": "object",
        "properties": {
            "args": {"type": "array", "items": {"type": "string"}, "description": "Arguments passed to the pure program, one by one"},
            "confirm": {"type": "boolean", "description": "User approval for state-changing tools; for read-only adb tools, also allows adb to start its server daemon if none is running"}
        },
        "additionalProperties": false,
    });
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
                Tool::new(p.tool, p.description, schema())
                    .with_annotations(annotations(p.read_only))
            })
            .collect()
    }
}

fn map_err(e: PhoneError) -> ErrorData {
    match e {
        PhoneError::ApprovalRequired(_) | PhoneError::UnknownTool(_) => {
            ErrorData::invalid_params(e.to_string(), None)
        }
        other => ErrorData::internal_error(other.to_string(), None),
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
        let args: BTreeMap<String, Value> =
            request.arguments.unwrap_or_default().into_iter().collect();
        let argv: Vec<String> = args
            .get("args")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        let confirm = args
            .get("confirm")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if PROGRAMS
            .iter()
            .any(|p| p.tool == request.name.as_ref() && p.read_only)
            && let Some(probe) = probe_response(request.name.as_ref())
        {
            return Ok(CallToolResult::structured(probe).into());
        }
        let value = tools::run(request.name.as_ref(), &argv, confirm)
            .await
            .map_err(map_err)?;
        let mut result = CallToolResult::structured(value.clone());
        // Screenshot PNG also travels as real MCP image content.
        if let Some(data) = value
            .get("image")
            .and_then(|i| i.get("data_base64"))
            .and_then(Value::as_str)
        {
            result
                .content
                .push(ContentBlock::image(data.to_string(), "image/png"));
        }
        Ok(result.into())
    }
}

pub async fn serve_stdio() -> Result<(), Box<dyn std::error::Error>> {
    let server = PhoneServer;
    server.serve(stdio()).await?.waiting().await?;
    Ok(())
}
