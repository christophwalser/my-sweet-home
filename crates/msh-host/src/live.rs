//! Answers the CLI and the MCP server when they control the running program (`msh-ipc`).
//! Commands go to the home of the window focused last; requests to render go to that window
//! (and its 3D window).

use crate::Host;
use msh_ipc::{Request, Response};
use serde_json::{Value, json};
use std::sync::Arc;

impl Host {
    /// Answers a request of the CLI or the MCP server.
    pub async fn answer(self: &Arc<Self>, request: Request) -> Response {
        let Request { id, method, params } = request;
        let result = match method.as_str() {
            "execute" => self.answer_execute(params).await,
            "capture_3d" => {
                let mode = params["mode"].as_str().map(str::to_owned);
                self.capture_3d(None, mode).await
            }
            "render_photo" => self.render_photo(&params).await,
            "render_video" => self.render_video(&params).await,
            "export_obj" => {
                self.export_obj(None, params["path"].as_str(), params["unit"].as_str())
                    .await
            }
            "status" => Ok(self.status()),
            other => Err(format!("unknown method '{other}'")),
        };
        match result {
            Ok(v) => Response::ok(id, v),
            Err(e) => Response::err(id, e),
        }
    }

    fn status(&self) -> Value {
        let focused = self.focused();
        let home = self
            .with_docs(|docs| {
                docs.get(&focused).map(|d| {
                    json!({
                        "name": d.doc.home().attrs.name,
                        "path": d.doc.path,
                        "modified": d.doc.modified,
                    })
                })
            })
            .flatten();
        json!({ "app": msh_core::app_info(), "home": home })
    }

    async fn answer_execute(self: &Arc<Self>, request: Value) -> Result<Value, String> {
        let command = request["command"]
            .as_str()
            .ok_or("missing \"command\"")?
            .to_owned();
        let mut params = request.get("params").cloned().unwrap_or(Value::Null);
        // A printed home includes the 3D view, which only a window can render
        if command == "export_document"
            && params["view_3d"] != Value::Bool(false)
            && params["view_3d_image"].is_null()
            && let Ok(image) = self.capture_3d(None, None).await
            && let Some(obj) = params.as_object_mut()
        {
            obj.insert("view_3d_image".into(), image["image_base64"].clone());
        }
        // Plans show the furniture from above, which only a window can render
        let plan_wanted = command == "export_plan"
            || (command == "export_document" && params["plan"] != Value::Bool(false));
        if plan_wanted
            && params["furniture_icons"] != "catalog"
            && params["top_views"].is_null()
            && let Ok(views) = self.top_views(None).await
            && let Some(obj) = params.as_object_mut()
        {
            obj.insert("top_views".into(), views);
        }
        let host = self.clone();
        tokio::task::spawn_blocking(move || host.execute(None, &command, params))
            .await
            .map_err(|e| e.to_string())?
    }
}
