mod commands;
mod pipe;
mod resources;
mod windows;

use msh_host::{Host, VIEW3D_PREFIX};
use std::sync::Arc;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let windows = windows::TauriWindows::default();
    let host = Host::new(windows.clone());
    let setup_host = host.clone();
    tauri::Builder::default()
        // A second start (e.g. a double click on a .sh3d file) opens its file in a new
        // window of the running app, which owns the pipe for the CLI and the MCP server
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            use tauri::Manager;
            match commands::file_argument(args.into_iter().skip(1)) {
                Some(path) => {
                    if let Err(e) = commands::open_window(app, Some(path), None) {
                        eprintln!("Cannot open a window: {e}");
                    }
                }
                None => {
                    let label = app.state::<Arc<Host>>().focused();
                    if let Some(w) = app.get_webview_window(&label) {
                        let _ = w.unminimize();
                        let _ = w.set_focus();
                    }
                }
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        // Links (`target="_blank"`) open in the browser of the system, see the capabilities
        .plugin(tauri_plugin_opener::init())
        // Size, position and maximized state of the windows are remembered
        .plugin(tauri_plugin_window_state::Builder::default().build())
        .manage(host)
        .register_asynchronous_uri_scheme_protocol("msh", |ctx, request, responder| {
            use tauri::Manager;
            let host = ctx.app_handle().state::<Arc<Host>>().inner().clone();
            std::thread::spawn(move || {
                responder.respond(resources::handle(&host, &request));
            });
        })
        .on_window_event(|window, event| {
            use tauri::Manager;
            let app = window.app_handle();
            let state = app.state::<Arc<Host>>();
            let label = window.label();
            match event {
                // The CLI and the MCP server control the home of the window focused last
                tauri::WindowEvent::Focused(true) => state.set_focused(label),
                tauri::WindowEvent::Destroyed if !label.starts_with(VIEW3D_PREFIX) => {
                    // A closed home is gone: its recovery copy and its 3D window too
                    state.close_doc(label);
                    if let Some(w) = app.get_webview_window(&format!("{}{label}", VIEW3D_PREFIX)) {
                        let _ = w.close();
                    }
                    // The app ends with its last home window
                    let homes_left = app
                        .webview_windows()
                        .keys()
                        .any(|l| l != label && !l.starts_with(VIEW3D_PREFIX));
                    if !homes_left {
                        app.exit(0);
                    } else if state.focused() == label
                        && let Some(next) = app
                            .webview_windows()
                            .keys()
                            .find(|l| *l != label && !l.starts_with(VIEW3D_PREFIX))
                    {
                        state.set_focused(next);
                    }
                }
                _ => {}
            }
        })
        .setup(move |app| {
            windows.set_app(app.handle().clone());
            pipe::start(setup_host.clone());
            setup_host.start_autosave();
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
            commands::startup_file,
            commands::current_home,
            commands::open_home,
            commands::execute,
            commands::capture_result,
            commands::catalog_load,
            commands::model_stage,
            commands::write_obj_files,
            commands::write_binary_file,
            commands::export_obj,
            commands::capture_3d_image,
            commands::save_image,
            commands::save_file,
            commands::read_file,
            commands::file_exists,
            commands::new_window,
            commands::recovery_list,
            commands::startup_recovery,
            commands::recovery_open,
            commands::recovery_discard,
            commands::set_autosave_interval,
            commands::perf_out,
            commands::perf_backend,
            commands::perf_write,
        ])
        .run(tauri::generate_context!())
        .expect("error while running the Tauri application");
}
