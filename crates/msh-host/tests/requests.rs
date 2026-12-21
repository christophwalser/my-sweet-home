//! Requests only a window can answer (images of the 3D view), and the live connection of the
//! CLI and the MCP server.

mod common;

use common::{TestWindows, add_wall, host, run};
use msh_host::Host;
use msh_ipc::{Request, Response};
use serde_json::{Value, json};
use std::future::Future;
use std::sync::Arc;
use tokio::task::JoinHandle;

/// A host with a home in `main` that nobody was told about yet.
fn host_with_home() -> (Arc<Host>, TestWindows) {
    let (host, windows) = host();
    add_wall(&host, Some("main"), 0.0);
    windows.take();
    (host, windows)
}

/// Starts a request and lets it run until it waits for the window.
async fn start<T: Send + 'static>(
    request: impl Future<Output = T> + Send + 'static,
) -> JoinHandle<T> {
    let task = tokio::spawn(request);
    for _ in 0..5 {
        tokio::task::yield_now().await;
    }
    task
}

/// The only event sent since the last call: window, name and payload.
fn asked(windows: &TestWindows) -> (String, String, Value) {
    let mut events = windows.take();
    assert_eq!(events.len(), 1, "{events:?}");
    let e = events.remove(0);
    (e.window.unwrap(), e.name, e.payload)
}

fn id(payload: &Value) -> u64 {
    payload["requestId"].as_u64().unwrap()
}

async fn answer(host: &Arc<Host>, method: &str, params: Value) -> Response {
    host.answer(Request {
        id: 7,
        method: method.into(),
        params,
    })
    .await
}

async fn error(host: &Arc<Host>, method: &str, params: Value) -> String {
    let r = answer(host, method, params).await;
    assert_eq!(r.id, 7);
    assert!(r.result.is_none());
    r.error.unwrap()
}

#[tokio::test(start_paused = true)]
async fn a_3d_image_comes_from_the_window() {
    let (host, windows) = host_with_home();
    let h = host.clone();
    let task = start(async move { h.capture_3d(None, Some("aerial".into())).await }).await;
    let (window, event, payload) = asked(&windows);
    assert_eq!((window.as_str(), event.as_str()), ("main", "capture-3d"));
    assert_eq!(payload["mode"], "aerial");
    host.finish_capture(id(&payload), Ok("data:image/png;base64,AAAA".into()));
    assert_eq!(
        task.await.unwrap(),
        Ok(json!({ "mime_type": "image/png", "image_base64": "AAAA" }))
    );
}

#[tokio::test(start_paused = true)]
async fn the_reason_of_a_window_is_passed_on() {
    let (host, windows) = host_with_home();
    let h = host.clone();
    let task = start(async move { h.capture_3d(None, None).await }).await;
    let (_, _, payload) = asked(&windows);
    host.finish_capture(id(&payload), Err("no 3D view".into()));
    assert_eq!(task.await.unwrap(), Err("no 3D view".into()));
}

#[tokio::test(start_paused = true)]
async fn without_a_home_requests_fail() {
    let (host, windows) = host();
    let none = Err("no home is open in the app".to_string());
    assert_eq!(host.capture_3d(None, None).await, none);
    assert_eq!(host.top_views(None).await, none);
    assert_eq!(host.export_obj(None, Some("a.obj"), None).await, none);
    assert_eq!(host.render_photo(&json!({})).await, none);
    assert_eq!(host.render_video(&json!({ "path": "a.mp4" })).await, none);
    assert_eq!(windows.take().len(), 0);
}

#[tokio::test(start_paused = true)]
async fn a_window_that_does_not_answer() {
    let (host, windows) = host_with_home();
    let before = tokio::time::Instant::now();
    assert_eq!(
        host.capture_3d(None, None).await,
        Err("the app did not deliver the 3D image in time".into())
    );
    assert_eq!(before.elapsed().as_secs(), 30);
    // Nobody waits for the late answer
    let (_, _, payload) = asked(&windows);
    assert!(!host.finish_capture(id(&payload), Ok("data:,AAAA".into())));
}

#[tokio::test(start_paused = true)]
async fn a_request_that_was_given_up_is_forgotten() {
    let (host, windows) = host_with_home();
    let h = host.clone();
    let task = start(async move { h.capture_3d(None, None).await }).await;
    let (_, _, payload) = asked(&windows);
    task.abort();
    assert!(task.await.unwrap_err().is_cancelled());
    assert!(!host.finish_capture(id(&payload), Ok("data:,AAAA".into())));
}

/// A photo may take half an hour: closing its home must not leave the caller waiting so long.
#[tokio::test(start_paused = true)]
async fn closing_a_home_ends_its_requests_at_once() {
    let (host, windows) = host_with_home();
    let before = tokio::time::Instant::now();
    let h = host.clone();
    let task = start(async move { h.render_photo(&json!({})).await }).await;
    let (_, _, payload) = asked(&windows);
    host.close_doc("main");
    assert_eq!(task.await.unwrap(), Err("the photo was cancelled".into()));
    assert_eq!(before.elapsed().as_secs(), 0);
    // Nobody waits for the answer
    assert!(!host.finish_capture(id(&payload), Ok("{}".into())));
}

#[tokio::test(start_paused = true)]
async fn closing_a_home_leaves_the_requests_of_other_homes() {
    let (host, windows) = host_with_home();
    windows.open("home-2");
    add_wall(&host, Some("home-2"), 0.0);
    windows.take();
    let h = host.clone();
    let task = start(async move { h.capture_3d(Some("main"), None).await }).await;
    let (_, _, payload) = asked(&windows);
    host.close_doc("home-2");
    assert!(host.finish_capture(id(&payload), Ok("data:image/png;base64,AAAA".into())));
    assert_eq!(task.await.unwrap().unwrap()["image_base64"], "AAAA");
}

#[tokio::test(start_paused = true)]
async fn an_unreachable_window_is_an_error_at_once() {
    let (host, windows) = host_with_home();
    windows.break_down();
    assert_eq!(
        host.capture_3d(None, None).await,
        Err("the window is gone".into())
    );
}

#[tokio::test(start_paused = true)]
async fn views_from_above_are_asked_of_the_home_window_only() {
    let (host, windows) = host_with_home();
    windows.open("view3d-main");
    let h = host.clone();
    let task = start(async move { h.top_views(Some("view3d-main")).await }).await;
    let (window, event, payload) = asked(&windows);
    assert_eq!(
        (window.as_str(), event.as_str()),
        ("main", "render-top-views")
    );
    assert!(host.finish_capture(id(&payload), Ok(r#"{ "a": "AAAA" }"#.into())));
    assert_eq!(task.await.unwrap(), Ok(json!({ "a": "AAAA" })));
}

#[tokio::test(start_paused = true)]
async fn a_3d_export_names_format_unit_and_the_whole_path() {
    let (host, windows) = host_with_home();
    for (file, unit, expected) in [
        ("a.obj", Some("MM"), ("obj", "mm")),
        ("a.GLB", None, ("glb", "cm")),
    ] {
        let h = host.clone();
        let task = start(async move { h.export_obj(None, Some(file), unit).await }).await;
        let (_, event, payload) = asked(&windows);
        assert_eq!(event, "export-obj");
        assert_eq!(
            (&payload["format"], &payload["unit"]),
            (&json!(expected.0), &json!(expected.1))
        );
        let path = std::path::absolute(file).unwrap();
        assert_eq!(payload["path"], json!(path));
        host.finish_capture(id(&payload), Ok("[1]".into()));
        assert_eq!(task.await.unwrap(), Ok(json!([1])));
    }
}

#[tokio::test(start_paused = true)]
async fn photos_have_a_size_the_window_can_render() {
    let (host, windows) = host_with_home();
    let h = host.clone();
    let _task = start(async move {
        h.render_photo(&json!({ "width": 1, "quality": "draft" }))
            .await
    })
    .await;
    let (_, event, payload) = asked(&windows);
    assert_eq!(event, "render-photo");
    assert_eq!(
        payload,
        json!({
            "requestId": id(&payload),
            "width": 16,
            "height": 1200,
            "quality": "draft",
            "path": null,
        })
    );
}

#[tokio::test(start_paused = true)]
async fn a_video_needs_two_key_points() {
    let (host, windows) = host_with_home();
    assert_eq!(
        host.render_video(&json!({ "path": "a.mp4" })).await,
        Err(
            "the camera path has 0 key point(s), at least two are needed \
             (add them with camera_path_add)"
                .into()
        )
    );
    for x in [0, 100] {
        run(
            &host,
            None,
            "camera_path_add",
            json!({ "x": x, "y": 0, "yaw": 0 }),
        );
    }
    windows.take();
    let h = host.clone();
    let _task = start(async move {
        h.render_video(&json!({ "path": "a.mp4", "frame_rate": 90 }))
            .await
    })
    .await;
    let (_, event, payload) = asked(&windows);
    assert_eq!(event, "render-video");
    assert_eq!(
        payload,
        json!({
            "requestId": id(&payload),
            "width": null,
            "height": null,
            "frameRate": 60,
            "quality": "draft",
            "path": std::path::absolute("a.mp4").unwrap(),
        })
    );
}

#[tokio::test(start_paused = true)]
async fn unknown_qualities_and_units_are_refused() {
    let (host, windows) = host_with_home();
    assert_eq!(
        host.render_photo(&json!({ "quality": "super" })).await,
        Err("unknown quality 'super' (draft, good or best)".into())
    );
    assert_eq!(
        host.export_obj(None, Some("a.obj"), Some("ft")).await,
        Err("unknown unit 'ft' (cm, mm, m or in)".into())
    );
    assert_eq!(
        host.export_obj(None, None, None).await,
        Err("missing \"path\"".into())
    );
    assert_eq!(windows.take().len(), 0);
}

#[tokio::test(start_paused = true)]
async fn the_status_names_the_app_and_the_home() {
    let (host, _) = host();
    let status = answer(&host, "status", json!({})).await.result.unwrap();
    assert_eq!(status["app"], json!(msh_core::app_info()));
    assert_eq!(status["home"], Value::Null);
    run(&host, None, "home_new", json!({ "name": "A" }));
    let status = answer(&host, "status", json!({})).await.result.unwrap();
    assert_eq!(
        status["home"],
        json!({ "name": "A", "path": null, "modified": false })
    );
}

#[tokio::test(start_paused = true)]
async fn commands_run_on_the_home_focused_last() {
    let (host, _) = host_with_home();
    host.set_focused("home-2");
    let wall = json!({ "x_start": 0, "y_start": 0, "x_end": 300, "y_end": 0 });
    let r = answer(
        &host,
        "execute",
        json!({ "command": "wall_add", "params": wall }),
    )
    .await;
    assert!(r.result.unwrap()["id"].is_string());
    assert_eq!(common::walls(&host, "home-2"), 1);
}

#[tokio::test(start_paused = true)]
async fn wrong_requests_say_what_is_wrong() {
    let (host, _) = host_with_home();
    assert_eq!(
        error(&host, "execute", json!({})).await,
        "missing \"command\""
    );
    assert_eq!(
        error(&host, "execute", json!({ "command": "nope" })).await,
        "unknown command 'nope'"
    );
    assert_eq!(error(&host, "x", json!({})).await, "unknown method 'x'");
}

/// Plans show the furniture from above, which only a window can render.
#[tokio::test(start_paused = true)]
async fn a_plan_asks_for_the_views_from_above_only_if_it_needs_them() {
    let (host, windows) = host_with_home();
    let export = |params: Value| {
        let host = host.clone();
        let mut params = params;
        params["path"] = json!(std::env::temp_dir().join("msh-host-plan.svg"));
        async move {
            answer(
                &host,
                "execute",
                json!({ "command": "export_plan", "params": params }),
            )
            .await
        }
    };
    let task = start(export(json!({}))).await;
    let (_, event, payload) = asked(&windows);
    assert_eq!(event, "render-top-views");
    host.finish_capture(id(&payload), Ok(r#"{ "images": {}, "pieces": {} }"#.into()));
    let r = task.await.unwrap();
    assert!(r.error.is_none(), "{:?}", r.error);
    for params in [
        json!({ "top_views": { "images": {}, "pieces": {} } }),
        json!({ "furniture_icons": "catalog" }),
    ] {
        let r = export(params).await;
        assert!(r.error.is_none(), "{:?}", r.error);
        assert_eq!(windows.take().len(), 0);
    }
}
