//! The window's own colour. It shows before the first page is drawn, and at the edges while the
//! window is resized. The page knows whether someone chose the light or the dark look, so it says
//! so here, and a small file keeps the answer for the next start.

use std::{fs, path::PathBuf};
use tauri::{window::Color, AppHandle, Manager};

const DARK: Color = Color(0x10, 0x11, 0x12, 0xff);
const LIGHT: Color = Color(0xff, 0xff, 0xff, 0xff);

fn file(app: &AppHandle) -> Option<PathBuf> {
    Some(app.path().app_config_dir().ok()?.join("look"))
}

fn paint(app: &AppHandle, light: bool) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let color = if light { LIGHT } else { DARK };
    if let Err(error) = window.set_background_color(Some(color)) {
        eprintln!("[WINDOW] could not set the window colour: {error}");
    }
}

/// Before the first page is drawn. Dark, unless someone chose light.
pub fn restore(app: &AppHandle) {
    let light = file(app)
        .and_then(|path| fs::read_to_string(path).ok())
        .is_some_and(|look| look.trim() == "light");
    paint(app, light);
    #[cfg(target_os = "macos")]
    hide_blank_page(app);
}

/// Called by the page when it starts and whenever someone switches.
#[tauri::command]
pub fn set_look(app: AppHandle, light: bool) {
    paint(&app, light);
    let look = if light { "light" } else { "dark" };
    let Some(path) = file(&app) else { return };
    if fs::read_to_string(&path).is_ok_and(|saved| saved == look) {
        return;
    }
    // Without the file, only the first moment of the next start has the wrong colour.
    let saved = path
        .parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| fs::write(&path, look));
    if let Err(error) = saved {
        eprintln!("[WINDOW] could not remember the look: {error}");
    }
}

/// Until a page is drawn, macOS shows the web view's own white background, which flashes on a dark
/// screen. Without it the window's colour shows through. Nothing else changes: the page paints its
/// own background over it.
#[cfg(target_os = "macos")]
fn hide_blank_page(app: &AppHandle) {
    use objc2::{msg_send, runtime::AnyObject, sel};
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let hidden = window.with_webview(|webview| unsafe {
        let view = &*webview.inner().cast::<AnyObject>();
        let known: bool = msg_send![view, respondsToSelector: sel!(_setDrawsBackground:)];
        if known {
            let _: () = msg_send![view, _setDrawsBackground: false];
        }
    });
    if let Err(error) = hidden {
        eprintln!("[WINDOW] could not hide the blank page: {error}");
    }
}
