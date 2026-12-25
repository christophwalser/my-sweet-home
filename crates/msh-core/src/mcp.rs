//! MCP (Model Context Protocol): the messages, without the way they travel.
//!
//! Answers the JSON-RPC 2.0 methods `initialize`, `ping`, `tools/list` and `tools/call`. The CLI
//! speaks it over stdin/stdout, the server over HTTP; what the tools do is up to [`Tools`].

use crate::registry::CommandSpec;
use serde_json::{Value, json};

/// Versions of the protocol this program speaks, the newest last.
pub const VERSIONS: [&str; 4] = ["2024-11-05", "2025-03-26", "2025-06-18", "2025-11-25"];

/// Name of the tool for an image of the 3D view, wherever there is one.
pub const VIEW_3D_TOOL: &str = "view_3d_image";

/// The tools of a program and what a client should know about them.
pub trait Tools {
    fn instructions(&self) -> String;
    /// The descriptions of the tools (see [`tool`]).
    fn list(&self) -> Vec<Value>;
    /// Runs a tool. An object with `image_base64` and `mime_type` becomes a picture for the
    /// client.
    fn call(&mut self, name: &str, params: Value) -> Result<Value, String>;
}

/// Answers a message; `None` for notifications.
pub fn handle(tools: &mut impl Tools, message: &Value) -> Option<Value> {
    // Notifications (no id) never get a response
    let id = message.get("id")?.clone();
    let method = message["method"].as_str().unwrap_or("");
    let params = &message["params"];
    let result = match method {
        "initialize" => json!({
            "protocolVersion": version_for(params["protocolVersion"].as_str()),
            "capabilities": { "tools": { "listChanged": false } },
            "serverInfo": { "name": "my-sweet-home", "version": crate::app_info().version },
            "instructions": tools.instructions(),
        }),
        "ping" => json!({}),
        "tools/list" => json!({ "tools": tools.list() }),
        "tools/call" => call(tools, params),
        _ => return Some(error(id, -32601, &format!("method not found: {method}"))),
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

/// The version the client asks for if it is known, else the newest: the client decides then.
fn version_for(wanted: Option<&str>) -> &'static str {
    let known = VERSIONS.iter().find(|v| Some(**v) == wanted);
    known.unwrap_or(&VERSIONS[VERSIONS.len() - 1])
}

pub fn error(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

/// A command as a tool.
pub fn tool(command: &CommandSpec) -> Value {
    let mut schema = command.params_schema.clone();
    if let Some(o) = schema.as_object_mut() {
        o.remove("$schema");
        o.remove("title");
        o.entry("properties").or_insert_with(|| json!({}));
    }
    // Not registered as modifying the home, but no reading either
    let changes = matches!(
        command.name,
        "home_new" | "home_open" | "home_save" | "edit_undo" | "edit_redo"
    );
    json!({
        "name": command.name,
        "description": command.description,
        "inputSchema": schema,
        "annotations": { "readOnlyHint": !command.modifies && !changes },
    })
}

/// The tool [`VIEW_3D_TOOL`].
pub fn view_3d_tool(description: &str) -> Value {
    json!({
        "name": VIEW_3D_TOOL,
        "description": description,
        "inputSchema": {
            "type": "object",
            "properties": {
                "mode": {
                    "type": "string",
                    "enum": ["aerial", "observer"],
                    "description": "\"aerial\" (default view from above) or \"observer\" (virtual visitor)",
                },
            },
        },
        "annotations": { "readOnlyHint": true },
    })
}

/// Runs a tool. Errors are reported as tool results with `isError`, as MCP specifies.
fn call(tools: &mut impl Tools, params: &Value) -> Value {
    let name = params["name"].as_str().unwrap_or("");
    let args = params.get("arguments").cloned().unwrap_or(Value::Null);
    let result = match tools.call(name, args) {
        Ok(result) => result,
        Err(e) => {
            return json!({ "content": [{ "type": "text", "text": e }], "isError": true });
        }
    };
    if let (Some(data), Some(mime)) = (
        result.get("image_base64").and_then(Value::as_str),
        result.get("mime_type").and_then(Value::as_str),
    ) {
        let caption = if name == VIEW_3D_TOOL {
            "3D view of the current home."
        } else {
            "Plan image of the current home (grid: 1 m)."
        };
        return json!({
            "content": [
                { "type": "image", "data": data, "mimeType": mime },
                { "type": "text", "text": caption },
            ],
            "isError": false,
        });
    }
    json!({
        "content": [{
            "type": "text",
            "text": serde_json::to_string_pretty(&result).unwrap_or_default(),
        }],
        "structuredContent": result,
        "isError": false,
    })
}

/// How homes are described, for the instructions of a server. `start`: the tools a home is
/// created or opened with.
pub fn conventions(start: &str) -> String {
    format!(
        "\
My Sweet Home edits Sweet Home 3D homes (.sh3d).
Units and coordinates: lengths in centimeters; plan coordinates with x to the right and y DOWN \
(towards the bottom of the plan); angles in degrees, clockwise; colors as #RRGGBB.
Typical workflow: {start} → wall_add_path with closed=true for the outer walls, \
wall_add_path for inner walls → room_add for each room (inside_point: any point inside the closed \
walls, or points: the inner outline) → \
catalog_search for doors, windows and furniture → furniture_add_in_wall for doors/windows, \
furniture_add for furniture → view_plan_image to check the result → home_save.
Walls are centered on their axis: a wall from (0,0) to (500,0) with thickness 20 covers y = -10..10. \
Use home_describe to get IDs and coordinates of existing elements. edit_duplicate copies elements \
(e.g. a furnished room); edit_copy / edit_paste also work across homes. Every change can be undone \
with edit_undo."
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Example;

    impl Tools for Example {
        fn instructions(&self) -> String {
            conventions("home_new")
        }

        fn list(&self) -> Vec<Value> {
            crate::Registry::standard()
                .list()
                .iter()
                .map(tool)
                .collect()
        }

        fn call(&mut self, name: &str, params: Value) -> Result<Value, String> {
            match name {
                "say" => Ok(params),
                "draw" => Ok(json!({ "image_base64": "AAAA", "mime_type": "image/png" })),
                _ => Err(format!("unknown command '{name}'")),
            }
        }
    }

    fn ask(method: &str, params: Value) -> Value {
        let message = json!({ "jsonrpc": "2.0", "id": 7, "method": method, "params": params });
        let answer = handle(&mut Example, &message).unwrap();
        assert_eq!(answer["id"], 7);
        answer
    }

    #[test]
    fn the_version_of_the_client_is_used_if_known() {
        for (wanted, used) in [
            (json!("2025-06-18"), "2025-06-18"),
            // Knows no `initialize` any more
            (json!("2026-07-28"), "2025-11-25"),
            (json!(null), "2025-11-25"),
        ] {
            let answer = ask("initialize", json!({ "protocolVersion": wanted }));
            assert_eq!(answer["result"]["protocolVersion"], used);
        }
    }

    #[test]
    fn notifications_get_no_answer() {
        let message = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
        assert!(handle(&mut Example, &message).is_none());
    }

    #[test]
    fn an_unknown_method_is_an_error() {
        // Clients of the newest protocol ask this first and go on with `initialize`
        assert_eq!(
            ask("server/discover", json!({}))["error"]["code"],
            json!(-32601)
        );
    }

    #[test]
    fn errors_of_a_tool_are_results() {
        let result = &ask("tools/call", json!({ "name": "x" }))["result"];
        assert_eq!(result["isError"], true);
        assert_eq!(result["content"][0]["text"], "unknown command 'x'");
        let result = &ask(
            "tools/call",
            json!({ "name": "say", "arguments": { "a": 1 } }),
        )["result"];
        assert_eq!(result["isError"], false);
        assert_eq!(result["structuredContent"], json!({ "a": 1 }));
    }

    #[test]
    fn a_picture_is_sent_as_one() {
        let result = &ask("tools/call", json!({ "name": "draw" }))["result"];
        let picture = json!({ "type": "image", "data": "AAAA", "mimeType": "image/png" });
        assert_eq!(result["content"][0], picture);
        assert_eq!(result["content"][1]["type"], "text");
    }

    #[test]
    fn commands_are_tools() {
        let tools = ask("tools/list", json!({}))["result"]["tools"].clone();
        let tool = |name| {
            let mut tools = tools.as_array().unwrap().iter();
            tools.find(|t| t["name"] == name).unwrap()
        };
        assert_eq!(tool("home_describe")["annotations"]["readOnlyHint"], true);
        assert_eq!(tool("home_save")["annotations"]["readOnlyHint"], false);
        assert_eq!(tool("wall_add")["inputSchema"]["type"], "object");
    }
}
