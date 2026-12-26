//! macOS menu bar, built from the UI's command registry (`src/commands.ts`). Items emit `MenuCommand`.

use serde::{Deserialize, Serialize};
use tauri::AppHandle;
#[cfg(target_os = "macos")]
use tauri::Wry;
#[cfg(target_os = "macos")]
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};

use crate::error::Result;

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct MenuEntry {
    /// A command id, or `-` for a separator.
    pub id: String,
    pub title: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct MenuSection {
    pub title: String,
    pub items: Vec<MenuEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
pub struct MenuCommand {
    pub id: String,
}

#[cfg(target_os = "macos")]
fn section(handle: &AppHandle, s: &MenuSection) -> tauri::Result<Submenu<Wry>> {
    let sub = Submenu::new(handle, &s.title, true)?;
    for e in &s.items {
        if e.id == "-" {
            sub.append(&PredefinedMenuItem::separator(handle)?)?;
        } else {
            sub.append(&MenuItem::with_id(handle, e.id.clone(), &e.title, true, None::<&str>)?)?;
        }
    }
    Ok(sub)
}

/// Installs the menu bar on macOS; other platforms keep their native decorations without a menu.
#[tauri::command]
pub fn menu_set(handle: AppHandle, sections: Vec<MenuSection>) -> Result<()> {
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (handle, sections);
        Ok(())
    }
    #[cfg(target_os = "macos")]
    install(&handle, &sections)
}

#[cfg(target_os = "macos")]
fn install(handle: &AppHandle, sections: &[MenuSection]) -> Result<()> {
    let handle = handle.clone();
    let app_menu = Submenu::with_items(
        &handle,
        "Bedrock",
        true,
        &[
            &PredefinedMenuItem::about(&handle, None, None)?,
            &PredefinedMenuItem::separator(&handle)?,
            &MenuItem::with_id(&handle, "settings", "Settings…", true, None::<&str>)?,
            &PredefinedMenuItem::separator(&handle)?,
            &PredefinedMenuItem::hide(&handle, None)?,
            &PredefinedMenuItem::hide_others(&handle, None)?,
            &PredefinedMenuItem::separator(&handle)?,
            &PredefinedMenuItem::quit(&handle, None)?,
        ],
    )?;
    // The system edit items keep undo, clipboard and dictation working in every text field.
    let edit = Submenu::with_items(
        &handle,
        "Edit",
        true,
        &[
            &PredefinedMenuItem::undo(&handle, None)?,
            &PredefinedMenuItem::redo(&handle, None)?,
            &PredefinedMenuItem::separator(&handle)?,
            &PredefinedMenuItem::cut(&handle, None)?,
            &PredefinedMenuItem::copy(&handle, None)?,
            &PredefinedMenuItem::paste(&handle, None)?,
            &PredefinedMenuItem::select_all(&handle, None)?,
        ],
    )?;
    let menu = Menu::new(&handle)?;
    menu.append(&app_menu)?;
    for (i, s) in sections.iter().enumerate() {
        menu.append(&section(&handle, s)?)?;
        if i == 0 {
            menu.append(&edit)?;
        }
    }
    let window = Submenu::with_items(
        &handle,
        "Window",
        true,
        &[
            &PredefinedMenuItem::minimize(&handle, None)?,
            &PredefinedMenuItem::maximize(&handle, None)?,
            &PredefinedMenuItem::fullscreen(&handle, None)?,
        ],
    )?;
    menu.append(&window)?;
    handle.set_menu(menu)?;
    Ok(())
}
