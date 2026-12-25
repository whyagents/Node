//! The window's own colour. It shows before the first page is drawn, and at the edges while the
//! window is resized. The page knows whether someone chose the light or the dark look, so it says
//! so here, and a small file keeps the answer for the next start.

use std::{fs, path::PathBuf};
use tauri::{window::Color, AppHandle, Context, Manager, Runtime};

const DARK: Color = Color(0x10, 0x11, 0x12, 0xff);
const LIGHT: Color = Color(0xff, 0xff, 0xff, 0xff);

/// In the app's own settings folder, for example `~/Library/Application Support/<identifier>`.
fn file(identifier: &str) -> Option<PathBuf> {
    Some(dirs::config_dir()?.join(identifier).join("look"))
}

/// Before the window is made, because Windows shows it before the app's setup runs.
/// Dark, unless someone chose light.
pub fn restore<R: Runtime>(context: &mut Context<R>) {
    let light = file(&context.config().identifier)
        .and_then(|path| fs::read_to_string(path).ok())
        .is_some_and(|look| look.trim() == "light");
    for window in &mut context.config_mut().app.windows {
        window.background_color = Some(if light { LIGHT } else { DARK });
    }
}

/// Called by the page when it starts and whenever someone switches.
#[tauri::command]
pub fn set_look(app: AppHandle, light: bool) {
    let (look, color) = if light {
        ("light", LIGHT)
    } else {
        ("dark", DARK)
    };
    if let Some(window) = app.get_webview_window("main") {
        if let Err(error) = window.set_background_color(Some(color)) {
            eprintln!("[WINDOW] could not set the window colour: {error}");
        }
    }
    let Some(path) = file(&app.config().identifier) else {
        return;
    };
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
pub fn hide_blank_page(app: &AppHandle) {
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
