//! What Claude (or another MCP client) can do on the server: the commands of the editor, each with
//! the name of the home it is for. There is no session, so nothing is lost when the server starts
//! again, and two chats do not get in each other's way.
//!
//! Homes can be created and saved, but not deleted, renamed or replaced.

use crate::hub::Hub;
use msh_core::access::Access;
use msh_core::mcp::{self, Tools};
use msh_host::Lane;
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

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
             anyone. Changes are kept by the server, but only home_save writes them to the file: \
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
            _ => {
                let home = params.as_object_mut().and_then(|p| p.remove("home"));
                let home = home.as_ref().and_then(Value::as_str);
                self.hub.execute_for_claude(home, name, params)
            }
        }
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
