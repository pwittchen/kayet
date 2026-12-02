// Prevents an additional console window on Windows in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod chrome;
mod cli;
mod commands;
mod config;
mod default_app;
mod editorconfig;
mod export;
mod fs_ops;
mod git;
mod image_cache;
mod markdown;
mod menu;
mod recovery;
mod search;
mod themes;
mod update;
mod workspace;

use serde::Serialize;
use tauri::menu::MenuEvent;
use tauri::{
    AppHandle, DragDropEvent, Emitter, LogicalPosition, LogicalSize, Manager, WebviewWindow,
    Window, WindowEvent,
};

use commands::AppState;

#[derive(Clone, Serialize)]
struct Dropped {
    path: String,
}

fn main() {
    chrome::enable_spell_checking();
    let config = config::load_from(&config::config_path());
    let (workspace, fell_back) = workspace::resolve(&config.workspace.path);
    let notice = fell_back.then(|| {
        format!(
            "Workspace {} no longer exists — using the default workspace.",
            config.workspace.path
        )
    });
    let mut config = config;
    if fell_back {
        config.workspace.path = config::contract_tilde(&workspace);
    }

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState::new(config, &workspace, notice))
        .menu(menu::build)
        .on_menu_event(|app, event| on_menu_event(app, &event))
        .setup(|app| {
            let state = app.state::<AppState>();
            state.save_config();
            state.start_watcher(app.handle());
            state.refresh_recent_menu(app.handle());
            update::start_background_checks(app.handle());
            let _ = app
                .asset_protocol_scope()
                .allow_directory(image_cache::dir(), false);
            for file in state.config.lock().unwrap().session.restored_files() {
                if let Some(dir) = std::path::Path::new(file).parent() {
                    let _ = app.asset_protocol_scope().allow_directory(dir, true);
                }
            }

            let window = app
                .get_webview_window("main")
                .expect("main window is defined in tauri.conf.json");
            restore_geometry(&window, &state);
            chrome::set_traffic_lights_visible(&window, false);
            // The window goes on screen transparent: a hidden web view doesn't render, so it
            // would still be empty when shown. The frontend makes it opaque once its first
            // screen is painted (`show_window`), so launch never flashes an empty web view.
            // Made opaque anyway if that never comes.
            chrome::set_window_opaque(&window, false);
            window.show()?;
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_secs(3));
                if !commands::WINDOW_SHOWN.load(std::sync::atomic::Ordering::Relaxed) {
                    commands::show_window(window);
                }
            });
            Ok(())
        })
        .on_window_event(on_window_event)
        .invoke_handler(invoke_handler())
        .build(tauri::generate_context!())
        .expect("error while building kayet")
        .run(|app, event| {
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Opened { urls } = event {
                let paths: Vec<_> = urls.iter().filter_map(|u| u.to_file_path().ok()).collect();
                app.state::<AppState>().open_paths(app, &paths);
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.unminimize();
                    let _ = window.set_focus();
                }
            }
            #[cfg(not(target_os = "macos"))]
            let _ = (app, event);
        });
}

/// The frontend's API (see `commands`).
fn invoke_handler() -> impl Fn(tauri::ipc::Invoke) -> bool + Send + Sync + 'static {
    tauri::generate_handler![
        commands::get_config,
        commands::set_config,
        commands::config_file,
        commands::reload_config,
        commands::get_theme,
        commands::list_themes,
        commands::system_appearance,
        commands::get_workspace,
        commands::set_workspace,
        commands::reset_workspace,
        commands::take_notice,
        commands::config_changed,
        commands::take_opened,
        commands::add_recent,
        commands::recent_files,
        commands::allow_recent,
        commands::install_cli,
        commands::make_default_editor,
        commands::check_for_updates,
        commands::answer_update,
        commands::get_changelog,
        commands::mark_changelog_seen,
        commands::restart_app,
        commands::list_dir,
        commands::list_files,
        commands::git_status,
        commands::search_workspace,
        commands::read_file,
        commands::write_file,
        commands::editor_config,
        commands::save_image,
        commands::write_recovery,
        commands::clear_recovery,
        commands::load_recovery,
        commands::create_file,
        commands::create_dir,
        commands::rename,
        commands::trash,
        commands::reveal,
        commands::open_external,
        commands::render_markdown,
        commands::render_export,
        commands::read_image,
        commands::cache_image,
        commands::export_pdf,
        commands::set_chrome_visible,
        commands::show_window,
        commands::set_menu_check,
        commands::set_export_enabled,
        commands::set_appearance_enabled,
        commands::open_file_dialog,
        commands::save_file_dialog,
        commands::pick_workspace,
        commands::show_context_menu,
        commands::bench_dir,
        commands::bench_report,
    ]
}

/// Open Recent is handled here, as the backend owns the list; everything else goes to the frontend.
fn on_menu_event(app: &AppHandle, event: &MenuEvent) {
    let id = event.id().0.as_str();
    let state = app.state::<AppState>();
    if id == menu::CLEAR_RECENT {
        state.clear_recent(app);
    } else if let Some(index) = id.strip_prefix(menu::RECENT_PREFIX) {
        if let Ok(index) = index.parse() {
            state.open_recent(app, index);
        }
    } else {
        let _ = app.emit("menu", id);
    }
}

fn on_window_event(window: &Window, event: &WindowEvent) {
    let app = window.app_handle();
    let state = app.state::<AppState>();
    match event {
        WindowEvent::Moved(_) | WindowEvent::Resized(_) => {
            if let Some(w) = app.get_webview_window(window.label()) {
                remember_geometry(&w, &state);
            }
        }
        WindowEvent::Destroyed => state.save_config(),
        // The event's theme is the app's (pinned by a theme), so report the system setting.
        WindowEvent::ThemeChanged(_) => {
            let _ = app.emit("theme://changed", chrome::system_appearance());
        }
        WindowEvent::DragDrop(DragDropEvent::Drop { paths, .. }) => {
            if let Some(file) = paths.iter().find(|p| p.is_file()) {
                let path = state.allow(app, file);
                let _ = app.emit(
                    "file://dropped",
                    Dropped {
                        path: path.to_string_lossy().into_owned(),
                    },
                );
            }
        }
        _ => {}
    }
}

fn restore_geometry(window: &WebviewWindow, state: &AppState) {
    let geometry = state.config.lock().unwrap().window.clone();
    let _ = window.set_size(LogicalSize::new(geometry.width, geometry.height));
    if geometry.has_position() {
        let _ = window.set_position(LogicalPosition::new(geometry.x, geometry.y));
    } else {
        let _ = window.center();
    }
}

fn remember_geometry(window: &WebviewWindow, state: &AppState) {
    let special = window.is_fullscreen().unwrap_or(false)
        || window.is_minimized().unwrap_or(false)
        || window.is_maximized().unwrap_or(false);
    if special || !window.is_visible().unwrap_or(false) {
        return;
    }
    let (Ok(scale), Ok(pos), Ok(size)) = (
        window.scale_factor(),
        window.outer_position(),
        window.inner_size(),
    ) else {
        return;
    };
    let pos = pos.to_logical::<i32>(scale);
    let size = size.to_logical::<u32>(scale);
    let mut cfg = state.config.lock().unwrap();
    cfg.window.x = pos.x;
    cfg.window.y = pos.y;
    cfg.window.width = size.width;
    cfg.window.height = size.height;
}
