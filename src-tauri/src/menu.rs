//! The macOS menu bar. Other systems have none: Talcum's menus are in its window.

use tauri::menu::{AboutMetadata, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::{App, Manager};

const QUIT: &str = "quit";

/// Like Tauri's default menu, except that Quit closes the window first (the
/// predefined one ends the app at once, before the last keystrokes are saved),
/// and there is no Close Window, whose ⌘W closes a tab in Talcum.
pub fn set_up(app: &App) -> tauri::Result<()> {
    let handle = app.handle();
    let name = app.package_info().name.clone();
    let about = AboutMetadata {
        name: Some(name.clone()),
        version: Some(app.package_info().version.to_string()),
        copyright: app.config().bundle.copyright.clone(),
        ..Default::default()
    };
    let separator = || PredefinedMenuItem::separator(handle);
    let menu = Menu::with_items(
        handle,
        &[
            &Submenu::with_items(
                handle,
                &name,
                true,
                &[
                    &PredefinedMenuItem::about(handle, None, Some(about))?,
                    &separator()?,
                    &PredefinedMenuItem::services(handle, None)?,
                    &separator()?,
                    &PredefinedMenuItem::hide(handle, None)?,
                    &PredefinedMenuItem::hide_others(handle, None)?,
                    &PredefinedMenuItem::show_all(handle, None)?,
                    &separator()?,
                    &MenuItem::with_id(handle, QUIT, format!("Quit {name}"), true, Some("Cmd+Q"))?,
                ],
            )?,
            &Submenu::with_items(
                handle,
                "Edit",
                true,
                &[
                    &PredefinedMenuItem::undo(handle, None)?,
                    &PredefinedMenuItem::redo(handle, None)?,
                    &separator()?,
                    &PredefinedMenuItem::cut(handle, None)?,
                    &PredefinedMenuItem::copy(handle, None)?,
                    &PredefinedMenuItem::paste(handle, None)?,
                    &PredefinedMenuItem::select_all(handle, None)?,
                ],
            )?,
            &Submenu::with_items(
                handle,
                "Window",
                true,
                &[
                    &PredefinedMenuItem::minimize(handle, None)?,
                    &PredefinedMenuItem::maximize(handle, None)?,
                    &separator()?,
                    &PredefinedMenuItem::fullscreen(handle, None)?,
                ],
            )?,
        ],
    )?;
    app.set_menu(menu)?;
    app.on_menu_event(|app, event| {
        if event.id() == QUIT {
            match app.get_webview_window("main") {
                // The page saves, then lets the window close, which ends the app.
                Some(window) => {
                    let _ = window.close();
                }
                None => app.exit(0),
            }
        }
    });
    Ok(())
}
