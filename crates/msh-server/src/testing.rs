//! Servers for the tests: every test has its own homes, all share the recovery folder.

use crate::folders::Folders;
use crate::hub::{Browser, Hub, Times};
use msh_core::Document;
use msh_core::access::Access;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

/// A data folder of its own, deleted at the end.
pub struct Data(pub PathBuf);

impl Data {
    pub fn new() -> Self {
        let tests = std::env::temp_dir().join("msh-tests");
        std::fs::create_dir_all(&tests).unwrap();
        // The program uses the folder without links as well
        let tests = tests.canonicalize().unwrap();
        // For the whole process, so the data of the user is not touched
        msh_catalog::folders::set_data_dir(tests.join(format!("server-{}", std::process::id())));
        Self(tests.join(format!("server-{}", uuid::Uuid::new_v4())))
    }

    /// The folder the libraries of all tests lie in, for the one test that changes them.
    pub fn of_the_process() -> Self {
        drop(Self::new());
        Self(msh_catalog::folders::data_dir().unwrap())
    }

    /// A server on this folder; a second one is the server after a restart.
    pub fn hub(&self) -> Arc<Hub> {
        self.hub_unloading(Duration::from_secs(1800))
    }

    pub fn hub_unloading(&self, unload: Duration) -> Arc<Hub> {
        let folders = Folders::new(&self.0).unwrap();
        Hub::new(folders, Times { unload }, "build-1".into())
    }

    pub fn walls(&self, file: &str) -> usize {
        let doc = Document::open(&self.0.join(file)).unwrap();
        doc.home().walls.len()
    }
}

impl Drop for Data {
    fn drop(&mut self) {
        if msh_catalog::folders::data_dir().as_ref() == Some(&self.0) {
            // The other tests keep their recovery copies here
            for own in ["homes", "libraries", "tmp"] {
                let _ = std::fs::remove_dir_all(self.0.join(own));
            }
            return;
        }
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A server with the empty home "Haus".
pub fn hub() -> (Data, Arc<Hub>) {
    let data = Data::new();
    let hub = data.hub();
    hub.create("Haus", 250.0).unwrap();
    (data, hub)
}

/// A browser with an open home.
pub struct Tab {
    pub hub: Arc<Hub>,
    pub browser: Browser,
    pub hello: Value,
}

impl Tab {
    pub fn open(hub: &Arc<Hub>, name: &str) -> Self {
        Self::with_role(hub, name, Access::Editor)
    }

    pub fn with_role(hub: &Arc<Hub>, name: &str, role: Access) -> Self {
        let mut browser = hub.enter(name, role).unwrap();
        let first: Value = serde_json::from_str(&browser.messages.try_recv().unwrap()).unwrap();
        Self {
            hub: hub.clone(),
            browser,
            hello: first["hello"].clone(),
        }
    }

    /// All messages waiting for the browser.
    pub fn receive(&mut self) -> Vec<Value> {
        std::iter::from_fn(|| self.browser.messages.try_recv().ok())
            .map(|m| serde_json::from_str(&m).unwrap())
            .collect()
    }

    /// Runs a command; returns what the browser gets, the answer last.
    pub fn run(&mut self, command: &str, params: Value) -> Vec<Value> {
        let call = json!({ "id": 5, "execute": { "command": command, "params": params } });
        self.hub.answer(&self.browser.id, &call.to_string());
        self.receive()
    }

    /// Answers a question of the server as the page does; returns what the server says to that.
    pub fn answer(&mut self, question: &Value, data: Option<&str>, error: Option<&str>) -> Value {
        let id = &question["payload"]["requestId"];
        let answer = json!({ "requestId": id, "data": data, "error": error });
        let message = json!({ "id": 6, "answer": answer });
        self.hub.answer(&self.browser.id, &message.to_string());
        self.receive().pop().unwrap()
    }

    /// Runs a command that must succeed.
    pub fn ok(&mut self, command: &str, params: Value) -> Value {
        let mut got = self.run(command, params);
        let answer = got.pop().unwrap();
        assert!(answer.get("error").is_none(), "{command}: {answer}");
        answer["ok"].clone()
    }

    pub fn add_wall(&mut self) -> String {
        let wall = json!({ "x_start": 0, "y_start": 0, "x_end": 300, "y_end": 0 });
        self.ok("wall_add", wall)["id"].as_str().unwrap().to_owned()
    }

    pub fn leave(self) {
        self.hub.leave(&self.browser.id);
    }
}

/// Number of walls of a home as a browser loads it.
pub fn walls(hub: &Hub, name: &str) -> usize {
    view(hub, name)["home"]["walls"].as_array().unwrap().len()
}

pub fn view(hub: &Hub, name: &str) -> Value {
    serde_json::from_str(&hub.view(name).unwrap()).unwrap()
}
