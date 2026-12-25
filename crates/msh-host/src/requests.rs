//! Requests only a window can answer: images of the 3D view, photos, videos and 3D exports. The
//! window gets an event with a `requestId` and answers through [`Host::finish_capture`].

use crate::{Capture, Host, VIEW3D_PREFIX, home_label};
use serde::Serialize;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::atomic::Ordering;
use std::time::Duration;
use tokio::sync::oneshot;

const NO_HOME: &str = "no home is open in the app";

/// What a window is asked for.
struct Question {
    event: &'static str,
    /// How long to wait for the answer
    timeout: Duration,
    /// Error if the window does not answer in time
    late: &'static str,
    /// Error if the request was dropped without an answer
    cancelled: &'static str,
}

const CAPTURE: Question = Question {
    event: "capture-3d",
    timeout: Duration::from_secs(30),
    late: "the app did not deliver the 3D image in time",
    cancelled: "capture was cancelled",
};

/// The views of the furniture from above for plan exports.
const TOP_VIEWS: Question = Question {
    event: "render-top-views",
    // Models may still be loading
    timeout: Duration::from_secs(180),
    late: "the app did not render the views from above in time",
    cancelled: "rendering the views from above was cancelled",
};

/// The 3D view as OBJ or glTF.
const EXPORT: Question = Question {
    event: "export-obj",
    // Models may still be loading
    timeout: Duration::from_secs(120),
    late: "the app did not finish the 3D export in time",
    cancelled: "the export was cancelled",
};

const PHOTO: Question = Question {
    event: "render-photo",
    // Path tracing at "best" quality takes minutes
    timeout: Duration::from_secs(30 * 60),
    late: "the app did not finish the photo in time",
    cancelled: "the photo was cancelled",
};

/// A video along the camera path.
const VIDEO: Question = Question {
    event: "render-video",
    // Path traced videos take hours
    timeout: Duration::from_secs(12 * 3600),
    late: "the app did not finish the video in time",
    cancelled: "the video was cancelled",
};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Asked<T> {
    request_id: u64,
    #[serde(flatten)]
    details: T,
}

#[derive(Serialize)]
struct NoDetails {}

#[derive(Serialize)]
struct CaptureDetails {
    mode: Option<String>,
}

#[derive(Serialize)]
struct ExportDetails {
    path: String,
    /// "obj" or "glb"
    format: &'static str,
    /// Unit of an OBJ file: "cm", "mm", "m" or "in" (glTF is in meters)
    unit: String,
}

#[derive(Serialize)]
struct PhotoDetails {
    width: u32,
    height: u32,
    quality: String,
    path: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct VideoDetails {
    width: Option<u32>,
    height: Option<u32>,
    frame_rate: Option<u32>,
    quality: String,
    path: String,
}

/// A request that waits for its window. Forgotten when nobody waits for it any more.
struct Waiting<'a> {
    host: &'a Host,
    id: u64,
}

impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        if let Ok(mut c) = self.host.captures.lock() {
            c.remove(&self.id);
        }
    }
}

fn absolute(path: &str) -> Result<String, String> {
    std::path::absolute(path)
        .map(|p| p.display().to_string())
        .map_err(|e| e.to_string())
}

fn quality(params: &Value, default: &str) -> Result<String, String> {
    let quality = params["quality"].as_str().unwrap_or(default);
    if !matches!(quality, "draft" | "good" | "best") {
        return Err(format!("unknown quality '{quality}' (draft, good or best)"));
    }
    Ok(quality.to_owned())
}

fn parse(answer: &str) -> Result<Value, String> {
    serde_json::from_str(answer).map_err(|e| e.to_string())
}

impl Host {
    /// The home window that has to answer: the given one, or the one focused last.
    fn window_with_home(&self, window: Option<&str>) -> Result<String, String> {
        let label = window.map_or_else(|| self.focused(), home_label);
        let open = self.with_docs(|docs| docs.contains_key(&label));
        if open == Some(true) {
            Ok(label)
        } else {
            Err(NO_HOME.into())
        }
    }

    /// Asks a home window (and its 3D window, if `with_3d`) and waits for the answer.
    async fn ask<T: Serialize>(
        &self,
        label: &str,
        with_3d: bool,
        question: &Question,
        details: T,
    ) -> Result<String, String> {
        let request_id = self.next_capture.fetch_add(1, Ordering::Relaxed);
        let (answer, answered) = oneshot::channel();
        self.captures.lock().map_err(|e| e.to_string())?.insert(
            request_id,
            Capture {
                window: label.to_owned(),
                answer,
            },
        );
        let _waiting = Waiting {
            host: self,
            id: request_id,
        };
        // Closed since the caller looked: `close_doc` did not know this request yet
        self.window_with_home(Some(label))?;
        let json = serde_json::to_string(&Asked {
            request_id,
            details,
        })
        .map_err(|e| e.to_string())?;
        self.windows.ask(label, question.event, json.clone())?;
        let view3d = format!("{VIEW3D_PREFIX}{label}");
        if with_3d && self.windows.is_open(&view3d) {
            self.windows.ask(&view3d, question.event, json)?;
        }
        tokio::time::timeout(question.timeout, answered)
            .await
            .map_err(|_| question.late.to_string())?
            .map_err(|_| question.cancelled.to_string())?
    }

    /// The answer of a window to a request: its result or the reason why there is none.
    /// Returns whether somebody was still waiting for it.
    pub fn finish_capture(&self, id: u64, result: Result<String, String>) -> bool {
        let waiting = self.captures.lock().ok().and_then(|mut c| c.remove(&id));
        waiting.is_some_and(|w| w.answer.send(result).is_ok())
    }

    /// A PNG of the 3D view, rendered by the window that shows it.
    pub async fn capture_3d(
        &self,
        window: Option<&str>,
        mode: Option<String>,
    ) -> Result<Value, String> {
        let label = self.window_with_home(window)?;
        let data_url = self
            .ask(&label, true, &CAPTURE, CaptureDetails { mode })
            .await?;
        let (_, base64) = data_url.split_once(',').ok_or("invalid image data")?;
        Ok(json!({ "mime_type": "image/png", "image_base64": base64 }))
    }

    /// The views of the furniture from above, rendered by the home window.
    pub async fn top_views(&self, window: Option<&str>) -> Result<Value, String> {
        let label = self.window_with_home(window)?;
        parse(&self.ask(&label, false, &TOP_VIEWS, NoDetails {}).await?)
    }

    /// Exports the 3D view and returns the written files: glTF binary for a path ending in
    /// .glb, else OBJ with MTL and textures in `unit` (default cm).
    pub async fn export_obj(
        &self,
        window: Option<&str>,
        path: Option<&str>,
        unit: Option<&str>,
    ) -> Result<Value, String> {
        let path = absolute(path.ok_or("missing \"path\"")?)?;
        let glb = Path::new(&path)
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("glb"));
        let unit = unit.unwrap_or("cm").to_ascii_lowercase();
        if !matches!(unit.as_str(), "cm" | "mm" | "m" | "in") {
            return Err(format!("unknown unit '{unit}' (cm, mm, m or in)"));
        }
        let label = self.window_with_home(window)?;
        let details = ExportDetails {
            path,
            format: if glb { "glb" } else { "obj" },
            unit,
        };
        parse(&self.ask(&label, true, &EXPORT, details).await?)
    }

    /// Renders a photo of the 3D view (written to `path` if given).
    pub async fn render_photo(&self, params: &Value) -> Result<Value, String> {
        let label = self.window_with_home(None)?;
        let quality = quality(params, "good")?;
        let size = |key: &str, default: u64| {
            params[key].as_u64().unwrap_or(default).clamp(16, 8000) as u32
        };
        let details = PhotoDetails {
            width: size("width", 1600),
            height: size("height", 1200),
            quality,
            path: params["path"].as_str().map(absolute).transpose()?,
        };
        parse(&self.ask(&label, true, &PHOTO, details).await?)
    }

    /// Renders a video along the camera path of the home and waits until it is written to
    /// `path`.
    pub async fn render_video(&self, params: &Value) -> Result<Value, String> {
        let label = self.window_with_home(None)?;
        let points = self
            .with_docs(|docs| {
                docs.get(&label)
                    .map(|d| msh_core::camera_path_len(d.doc.home()))
            })
            .flatten()
            .ok_or(NO_HOME)?;
        if points < 2 {
            return Err(format!(
                "the camera path has {points} key point(s), at least two are needed \
                 (add them with camera_path_add)"
            ));
        }
        let quality = quality(params, "draft")?;
        let path = absolute(params["path"].as_str().ok_or("missing \"path\"")?)?;
        let size = |key: &str| params[key].as_u64().map(|v| v.clamp(16, 3840) as u32);
        let details = VideoDetails {
            width: size("width"),
            height: size("height"),
            frame_rate: params["frame_rate"].as_u64().map(|v| v.clamp(1, 60) as u32),
            quality,
            path,
        };
        parse(&self.ask(&label, true, &VIDEO, details).await?)
    }
}
