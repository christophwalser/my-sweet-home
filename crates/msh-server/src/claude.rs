//! What Claude (or another MCP client) can do on the server: the commands of the editor, each with
//! the name of the home it is for. There is no session, so nothing is lost when the server starts
//! again, and two chats do not get in each other's way.
//!
//! Homes can be created and saved, but not deleted, renamed or replaced.

use crate::hub::Hub;
use crate::pictures;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use msh_core::access::Access;
use msh_core::mcp::{self, Tools, VIEW_3D_TOOL};
use msh_host::Lane;
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

/// Longest side of an image for Claude; it makes larger ones smaller itself.
const LONGEST_SIDE: u32 = 1568;

pub struct Claude {
    pub hub: Arc<Hub>,
    /// Address of the page, for files that are uploaded
    pub origin: String,
}

#[derive(Deserialize)]
struct NewHome {
    name: String,
    wall_height: Option<f32>,
}

impl Tools for Claude {
    fn instructions(&self) -> String {
        let conventions = mcp::conventions("home_list (or home_create)");
        let origin = &self.origin;
        format!(
            "{conventions}\n\
             The homes lie on a server of the user's household. Tools that work on a home need its \
             name as `home`. The user may have the home open and sees each change at once; people \
             may also edit it at the same time, and edit_undo takes back the last change of \
             anyone. view_3d_image shows the 3D view if the home is open in the full editor of a \
             browser; view_plan_image always works. Changes are kept by the server, but only home_save writes them to the file: \
             save when the user wants it.\n\
             Imports take files of the server only. A file of your machine is uploaded first, \
             e.g. `curl -T chair.obj -H \"Origin: {origin}\" {origin}/api/uploads/chair.obj`; the \
             `path` of the answer (tmp/ID/chair.obj) is the one for furniture_import, \
             texture_import, library_import and background_image_set. Files that belong to it \
             (materials, textures) go to the same address with `?with=ID`. Uploads are deleted \
             after a day."
        )
    }

    fn list(&self) -> Vec<Value> {
        let mut tools = vec![
            json!({
                "name": "home_list",
                "description": "Lists the homes on the server: name, size in bytes, time of the last change of the file (ms since 1970), whether there are unsaved changes, and in how many browsers it is open.",
                "inputSchema": { "type": "object", "properties": {} },
                "annotations": { "readOnlyHint": true },
            }),
            json!({
                "name": "home_create",
                "description": "Creates a new, empty home on the server. A name that is taken is an error.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "name": { "type": "string", "description": "Name of the home" },
                        "wall_height": { "type": "number", "description": "Default wall height in cm (default 250)" },
                    },
                    "required": ["name"],
                },
                "annotations": { "readOnlyHint": false },
            }),
        ];
        let mut view = mcp::view_3d_tool(
            "Returns an image of the 3D view (aerial view or virtual visit). It is drawn by a \
             browser that has the home open in the full editor, and shows the view there.",
        );
        name_the_home(&mut view["inputSchema"]);
        tools.push(view);
        let commands = self.hub.registry().list().iter();
        tools.extend(commands.filter(|c| c.access != Access::Desktop).map(|c| {
            let mut tool = mcp::tool(c);
            let schema = &mut tool["inputSchema"];
            // Files are written by the server only
            for (name, _) in c.path_params().iter().filter(|(_, kind)| *kind == "output") {
                if let Some(p) = schema["properties"].as_object_mut() {
                    p.remove(*name);
                }
            }
            if msh_host::lane(c.name) == Lane::Home {
                name_the_home(schema);
            }
            tool
        }));
        tools
    }

    fn call(&mut self, name: &str, mut params: Value) -> Result<Value, String> {
        match name {
            "home_list" => {
                let homes = self.hub.list().map_err(|e| e.to_string())?;
                Ok(json!({ "homes": homes }))
            }
            "home_create" => {
                let new: NewHome = serde_json::from_value(params).map_err(|e| e.to_string())?;
                self.hub
                    .create(&new.name, new.wall_height.unwrap_or(250.0))
                    .map_err(|e| e.to_string())?;
                Ok(json!({ "name": new.name }))
            }
            VIEW_3D_TOOL => {
                let mode = params["mode"].as_str();
                if !params["mode"].is_null() && !matches!(mode, Some("aerial" | "observer")) {
                    return Err("unknown 'mode' (aerial or observer)".into());
                }
                let home = params["home"].as_str();
                self.hub.view_3d(home, mode.map(str::to_owned)).map(fitted)
            }
            _ => {
                let home = params.as_object_mut().and_then(|p| p.remove("home"));
                let home = home.as_ref().and_then(Value::as_str);
                self.hub.execute_for_claude(home, name, params)
            }
        }
    }
}

/// The screen of a page can be much larger than what Claude looks at.
fn fitted(image: Value) -> Value {
    let data = image["image_base64"].as_str().unwrap_or_default();
    let data = STANDARD.decode(data).unwrap_or_default();
    match pictures::fitted(&data, LONGEST_SIDE) {
        Some(p) => json!({ "mime_type": p.content_type, "image_base64": STANDARD.encode(p.data) }),
        None => image,
    }
}

/// Adds the parameter `home` to the schema of a command.
fn name_the_home(schema: &mut Value) {
    schema["properties"]["home"] =
        json!({ "type": "string", "description": "Name of the home, see home_list" });
    if let Some(required) = schema["required"].as_array_mut() {
        required.insert(0, json!("home"));
    } else {
        schema["required"] = json!(["home"]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{Data, Tab, hub, walls};

    fn claude(hub: &Arc<Hub>) -> Claude {
        Claude {
            hub: hub.clone(),
            origin: "https://homes.test".into(),
        }
    }

    fn wall() -> Value {
        json!({ "home": "Haus", "x_start": 0, "y_start": 0, "x_end": 300, "y_end": 0 })
    }

    #[test]
    fn browsers_see_what_claude_changes() {
        let (_data, hub) = hub();
        let mut a = Tab::open(&hub, "Haus");
        claude(&hub).call("wall_add", wall()).unwrap();
        let got = a.receive();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0]["event"], "home-changed");
        assert_eq!(got[0]["payload"]["by"], "mcp");
        assert_eq!(got[0]["payload"]["base"], a.hello["seq"]);
    }

    #[test]
    fn a_home_nobody_has_open_can_be_changed_saved_and_undone() {
        let (data, hub) = hub();
        let mut claude = claude(&hub);
        claude.call("wall_add", wall()).unwrap();
        assert_eq!(data.walls("homes/Haus.sh3d"), 0);
        claude.call("home_save", json!({ "home": "Haus" })).unwrap();
        claude.call("edit_undo", json!({ "home": "Haus" })).unwrap();
        assert_eq!(walls(&hub, "Haus"), 0);
        assert_eq!(data.walls("homes/Haus.sh3d"), 1);
    }

    #[test]
    fn unsaved_changes_of_claude_survive_a_restart() {
        let (data, hub) = hub();
        claude(&hub).call("wall_add", wall()).unwrap();
        hub.shut_down();
        assert_eq!(walls(&data.hub(), "Haus"), 1);
    }

    #[test]
    fn homes_can_be_listed_and_created() {
        let (_data, hub) = hub();
        let mut claude = claude(&hub);
        claude
            .call("home_create", json!({ "name": "Neu" }))
            .unwrap();
        let homes = claude.call("home_list", Value::Null).unwrap();
        assert_eq!(homes["homes"].as_array().unwrap().len(), 2);
        assert!(
            claude
                .call("home_create", json!({ "name": "Neu" }))
                .is_err()
        );
        assert!(
            claude
                .call("home_create", json!({ "name": "../x" }))
                .is_err()
        );
    }

    #[test]
    fn homes_cannot_be_replaced_or_written_elsewhere() {
        let (data, hub) = hub();
        let mut claude = claude(&hub);
        let target = data.0.join("x.sh3d");
        for (command, params) in [
            ("home_new", json!({ "home": "Haus" })),
            ("home_open", json!({ "home": "Haus", "path": target })),
            ("export_plan", json!({ "home": "Haus", "path": target })),
            ("home_save", json!({ "home": "Haus", "path": target })),
            ("home_save", json!(["x.sh3d"])),
            (
                "online_search",
                json!({ "source": "feed", "kind": "furniture", "url": target }),
            ),
            ("home_delete", json!({ "home": "Haus" })),
        ] {
            assert!(claude.call(command, params).is_err(), "{command}");
        }
        assert!(!target.exists());
        let tools = claude.list();
        for name in ["home_new", "home_open", "export_plan"] {
            assert!(tools.iter().all(|t| t["name"] != name), "{name}");
        }
    }

    #[test]
    fn a_missing_home_is_named() {
        let (_data, hub) = hub();
        let mut claude = claude(&hub);
        let error = claude.call("home_describe", json!({})).unwrap_err();
        assert_eq!(error, "'home' is missing (see home_list)");
        claude
            .call("home_describe", json!({ "home": "Haus" }))
            .unwrap();
        hub.rename("Haus", "Neu").unwrap();
        let error = claude
            .call("home_describe", json!({ "home": "Haus" }))
            .unwrap_err();
        assert_eq!(error, "there is no home of this name (see home_list)");
        // Commands that need no home
        claude.call("library_list", json!({})).unwrap();
    }

    #[test]
    fn uploaded_files_can_be_used() {
        let (_data, hub) = hub();
        let (file, shown) = hub.folders().new_file_upload("plan.png", None).unwrap();
        let png = image::RgbImage::new(20, 10);
        png.save(file).unwrap();
        let mut params = json!({
            "home": "Haus", "path": shown, "scale_distance": 100,
            "x_start": 0, "y_start": 0, "x_end": 10, "y_end": 0,
        });
        let mut claude = claude(&hub);
        claude.call("background_image_set", params.clone()).unwrap();
        params["path"] = json!("homes/Haus.sh3d");
        assert!(claude.call("background_image_set", params).is_err());
    }

    #[test]
    fn every_tool_has_a_schema_clients_accept() {
        let (_data, hub) = hub();
        let tools = claude(&hub).list();
        assert!(tools.len() > 100);
        for tool in tools {
            let name = tool["name"].as_str().unwrap();
            let schema = &tool["inputSchema"];
            assert_eq!(schema["type"], "object", "{name}");
            let required = schema["required"].as_array().cloned().unwrap_or_default();
            for r in &required {
                assert!(
                    schema["properties"].get(r.as_str().unwrap()).is_some(),
                    "{name}"
                );
            }
            let own = matches!(name, "home_list" | "home_create");
            assert_eq!(
                required.contains(&json!("home")),
                !own && msh_host::lane(name) == Lane::Home,
                "{name}"
            );
            assert!(
                !schema.to_string().contains(r#""x-msh-path":"output""#),
                "{name}"
            );
        }
    }

    /// Asks for an image of the 3D view and waits until the question is on its way.
    async fn look(hub: &Arc<Hub>, params: Value) -> tokio::task::JoinHandle<Result<Value, String>> {
        let mut claude = claude(hub);
        let looking = tokio::task::spawn_blocking(move || claude.call("view_3d_image", params));
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        looking
    }

    fn picture(width: u32, height: u32) -> String {
        let mut data = std::io::Cursor::new(Vec::new());
        let image = image::RgbImage::from_fn(width, height, |x, y| {
            image::Rgb([
                (x * 7 % 251) as u8,
                (y * 13 % 241) as u8,
                (x * y % 239) as u8,
            ])
        });
        image.write_to(&mut data, image::ImageFormat::Png).unwrap();
        let text = STANDARD.encode(data.into_inner());
        format!("data:image/png;base64,{text}")
    }

    #[tokio::test]
    async fn a_picture_of_a_page_reaches_claude() {
        let (_data, hub) = hub();
        let mut a = Tab::open(&hub, "Haus");
        let looking = look(&hub, json!({ "home": "Haus", "mode": "observer" })).await;
        let question = a.receive().pop().unwrap();
        assert_eq!(question["event"], "capture-3d");
        assert_eq!(question["payload"]["mode"], "observer");
        assert_eq!(
            a.answer(&question, Some(&picture(3000, 1500)), None),
            json!({ "id": 6, "ok": null })
        );
        let image = looking.await.unwrap().unwrap();
        let data = image["image_base64"].as_str().unwrap();
        let data = STANDARD.decode(data).unwrap();
        let read = image::load_from_memory(&data).unwrap();
        // Larger ones only cost Claude more
        assert_eq!((read.width(), read.height()), (1568, 784));
        let kind = image::guess_format(&data).unwrap().to_mime_type();
        assert_eq!(image["mime_type"], kind);

        let looking = look(&hub, json!({ "home": "Haus" })).await;
        let question = a.receive().pop().unwrap();
        a.answer(&question, None, Some("3D view not available"));
        assert_eq!(looking.await.unwrap().unwrap_err(), "3D view not available");
        let strange = claude(&hub).call("view_3d_image", json!({ "home": "Haus", "mode": "x" }));
        assert!(strange.is_err());
        assert!(a.receive().is_empty());
    }

    #[tokio::test]
    async fn the_editor_used_last_is_asked() {
        let (_data, hub) = hub();
        hub.create("Haus 2", 250.0).unwrap();
        let mut a = Tab::open(&hub, "Haus");
        let mut b = Tab::open(&hub, "Haus");
        let mut viewer = Tab::with_role(&hub, "Haus", Access::Viewer);
        let mut other = Tab::open(&hub, "Haus 2");
        let looking = look(&hub, json!({ "home": "Haus" })).await;
        let question = b.receive().pop().unwrap();
        b.answer(&question, Some(&picture(10, 10)), None);
        looking.await.unwrap().unwrap();
        assert!(a.receive().is_empty());

        a.add_wall();
        b.receive();
        viewer.ok("home_describe", json!({}));
        other.add_wall();
        let looking = look(&hub, json!({ "home": "Haus" })).await;
        let question = a.receive().pop().unwrap();
        a.answer(&question, Some(&picture(10, 10)), None);
        looking.await.unwrap().unwrap();
        for tab in [&mut b, &mut viewer, &mut other] {
            assert!(tab.receive().is_empty());
        }
    }

    #[tokio::test]
    async fn without_an_editor_there_is_no_3d_image() {
        let (_data, hub) = hub();
        let none = "open the home in a browser with the full editor to see it in 3D";
        let home = || json!({ "home": "Haus" });
        assert_eq!(look(&hub, home()).await.await.unwrap().unwrap_err(), none);
        let mut viewer = Tab::with_role(&hub, "Haus", Access::Viewer);
        let start = std::time::Instant::now();
        assert_eq!(look(&hub, home()).await.await.unwrap().unwrap_err(), none);
        assert!(start.elapsed().as_secs() < 5);
        assert!(viewer.receive().is_empty());
        let missing = look(&hub, json!({ "home": "x" })).await.await.unwrap();
        assert_eq!(
            missing.unwrap_err(),
            "there is no home of this name (see home_list)"
        );
    }

    #[tokio::test]
    async fn an_editor_that_is_closed_ends_the_waiting() {
        let (_data, hub) = hub();
        let a = Tab::open(&hub, "Haus");
        let looking = look(&hub, json!({ "home": "Haus" })).await;
        a.leave();
        let end = tokio::time::timeout(std::time::Duration::from_secs(5), looking).await;
        let error = end.expect("still waiting").unwrap().unwrap_err();
        assert_eq!(
            error,
            "the browser that shows the home was closed; try again"
        );
    }

    #[tokio::test]
    async fn only_the_asked_editor_can_answer() {
        let (_data, hub) = hub();
        hub.create("Haus 2", 250.0).unwrap();
        let mut a = Tab::open(&hub, "Haus");
        let mut other = Tab::open(&hub, "Haus 2");
        let looking = look(&hub, json!({ "home": "Haus" })).await;
        let question = a.receive().pop().unwrap();
        assert!(other.answer(&question, Some("x"), None)["error"].is_string());
        // The home may get another name in between
        hub.rename("Haus", "Neu").unwrap();
        a.receive();
        a.answer(&question, Some(&picture(10, 10)), None);
        assert!(looking.await.unwrap().is_ok());
    }

    #[test]
    fn a_file_replaced_during_a_command_is_noticed() {
        let (data, hub) = hub();
        let home = || json!({ "home": "Haus" });
        claude(&hub).call("home_describe", home()).unwrap();
        let mut busy = claude(&hub);
        let slow = json!({ "home": "Haus", "width": 4000 });
        let command = std::thread::spawn(move || busy.call("view_plan_image", slow));
        std::thread::sleep(std::time::Duration::from_millis(150));
        let mut new = msh_core::Document::new_home(None, 250.0);
        let wall = json!({ "x_start": 0, "y_start": 0, "x_end": 300, "y_end": 0 });
        hub.registry().execute(&mut new, "wall_add", wall).unwrap();
        new.file.save(data.0.join("homes/Haus.sh3d")).unwrap();
        assert!(
            !command.is_finished(),
            "the command was too fast for this test"
        );
        command.join().unwrap().unwrap();
        assert_eq!(walls(&hub, "Haus"), 1);
    }

    #[tokio::test]
    async fn viewers_cannot_answer() {
        let (_data, hub) = hub();
        let mut a = Tab::open(&hub, "Haus");
        let mut viewer = Tab::with_role(&hub, "Haus", Access::Viewer);
        let looking = look(&hub, json!({ "home": "Haus" })).await;
        let question = a.receive().pop().unwrap();
        let refused = viewer.answer(&question, None, Some("no"));
        assert!(refused["error"].is_string());
        a.answer(&question, Some(&picture(10, 10)), None);
        assert!(looking.await.unwrap().is_ok());
    }

    #[test]
    fn a_second_server_knows_claude_without_a_new_start() {
        let data = Data::new();
        data.hub().create("Haus", 250.0).unwrap();
        for walls in 1..3 {
            let hub = data.hub();
            claude(&hub).call("wall_add", wall()).unwrap();
            assert_eq!(crate::testing::walls(&hub, "Haus"), walls);
            hub.shut_down();
        }
    }
}
