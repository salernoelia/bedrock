//! Tauri shell: adapts the crates to IPC. No logic lives here.

mod accounts;
mod cal;
mod commands;
mod error;
mod events;
mod menu;
mod state;
mod sync;
#[cfg(desktop)]
mod watcher;

use std::sync::Arc;

use tauri::{Manager, RunEvent};
use tauri_specta::{Builder, Event, collect_commands, collect_events};

use state::App;

pub fn specta_builder() -> Builder<tauri::Wry> {
    // JSON numbers (property values) are JS numbers; no value here exceeds 2^53.
    Builder::<tauri::Wry>::new()
        .dangerously_cast_bigints_to_number()
        .commands(collect_commands![
            commands::app_init,
            commands::settings_save,
            commands::dir_pick,
            commands::dir_add,
            commands::dir_remove,
            commands::dir_update,
            commands::dir_open,
            commands::files_list,
            commands::workspace_load,
            commands::workspace_save,
            commands::doc_open,
            commands::doc_update,
            commands::doc_save,
            commands::doc_close,
            commands::docs_flush,
            commands::prop_set,
            commands::prop_keys,
            commands::note_create,
            commands::folder_create,
            commands::file_rename,
            commands::file_delete,
            commands::file_open_external,
            commands::file_reveal,
            commands::attachment_save,
            commands::text_read,
            commands::resolve_link,
            commands::link_text,
            commands::switcher_files,
            commands::switcher_tags,
            commands::tag_files,
            commands::tags,
            commands::backlinks,
            commands::search,
            commands::daily_note,
            commands::templates,
            commands::template_render,
            commands::drawing_load,
            commands::drawing_save,
            commands::drawing_create,
            commands::note_headings,
            commands::open_url,
            commands::log_error,
            accounts::account_login,
            accounts::account_add_dav,
            accounts::account_add_opencloud,
            accounts::account_update,
            accounts::account_remove,
            accounts::remote_folders,
            sync::sync_now,
            sync::sync_enable,
            sync::dir_add_remote,
            sync::sync_disable,
            menu::menu_set,
            cal::cal_sync,
            cal::cal_calendars,
            cal::cal_set_visible,
            cal::cal_default_list,
            cal::cal_set_default_list,
            cal::cal_tasks,
            cal::cal_task,
            cal::cal_day_tasks,
            cal::cal_day_task_create,
            cal::cal_task_create,
            cal::cal_task_update,
            cal::cal_task_complete,
            cal::cal_task_delete,
            cal::cal_move,
            cal::cal_events,
            cal::cal_event,
            cal::cal_event_create,
            cal::cal_event_update,
            cal::cal_event_delete,
            cal::cal_timezone,
            cal::contact_books,
            cal::contact_book_visible,
            cal::contacts,
            cal::contact_groups,
            cal::contact,
            cal::contact_create,
            cal::contact_update,
            cal::contact_delete,
        ])
        .events(collect_events![
            events::IndexChanged,
            events::DocReload,
            events::DocMoved,
            events::Notice,
            events::OpenPaths,
            events::CalChanged,
            sync::SyncStatus,
            menu::MenuCommand,
        ])
}

fn init_keyring() {
    #[cfg(target_os = "macos")]
    let store = apple_native_keyring_store::keychain::Store::new();
    #[cfg(target_os = "ios")]
    let store = apple_native_keyring_store::protected::Store::new();
    #[cfg(target_os = "windows")]
    let store = windows_native_keyring_store::Store::new();
    #[cfg(target_os = "linux")]
    let store = dbus_secret_service_keyring_store::Store::new();
    #[cfg(target_os = "android")]
    let store = android_native_keyring_store::Store::new();
    match store {
        Ok(s) => keyring_core::set_default_store(s),
        Err(e) => eprintln!("keychain unavailable: {e}"),
    }
}

/// Files opened from the OS: inside the open directory they open as its notes, elsewhere as loose files.
fn emit_opened(handle: &tauri::AppHandle, paths: Vec<String>) {
    let paths: Vec<String> = match handle.try_state::<Arc<App>>() {
        Some(app) => paths.iter().map(|p| app.ui_path(std::path::Path::new(p))).collect(),
        None => paths,
    };
    if !paths.is_empty() {
        let _ = events::OpenPaths { paths }.emit(handle);
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = specta_builder();
    let mut tauri_builder = tauri::Builder::default();
    #[cfg(desktop)]
    {
        tauri_builder = tauri_builder.plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            let paths = argv.into_iter().skip(1).filter(|a| a.ends_with(".md")).collect();
            emit_opened(app, paths);
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.set_focus();
            }
        }));
        // Reopens at the last size, position and maximized state.
        tauri_builder = tauri_builder.plugin(tauri_plugin_window_state::Builder::default().build());
    }
    #[cfg(desktop)]
    {
        tauri_builder = tauri_builder.on_menu_event(|app, event| {
            let _ = menu::MenuCommand { id: event.id().0.clone() }.emit(app);
        });
    }
    let app = tauri_builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_bedrock_native::init())
        .invoke_handler(builder.invoke_handler())
        .setup(move |app| {
            builder.mount_events(app)?;
            init_keyring();
            let data = app.path().app_data_dir()?;
            let state = App::new(data);
            #[cfg(mobile)]
            if let Ok(docs) = app.path().document_dir()
                && state.config().relocate(&docs)
                && let Err(e) = state.save_config()
            {
                eprintln!("could not save relocated directories: {e}");
            }
            app.manage(Arc::new(state));
            Ok(())
        })
        .build(tauri::generate_context!());
    let app = match app {
        Ok(a) => a,
        Err(e) => {
            eprintln!("failed to start: {e}");
            return;
        }
    };
    app.run(|handle, event| match event {
        #[cfg(any(target_os = "macos", target_os = "ios", target_os = "android"))]
        RunEvent::Opened { urls } => {
            let paths =
                urls.into_iter().filter_map(|u| u.to_file_path().ok()).map(|p| p.to_string_lossy().into_owned());
            emit_opened(handle, paths.collect());
        }
        RunEvent::Exit => {
            if let Some(app) = handle.try_state::<Arc<App>>() {
                let _ = app.docs.save_all();
            }
        }
        _ => {}
    });
}

#[cfg(test)]
mod tests {
    /// Regenerates the TypeScript bindings; `bun check` fails when the committed file differs.
    #[test]
    fn export_bindings() {
        super::specta_builder()
            .export(
                specta_typescript::Typescript::default().header("// Generated by tauri-specta. Do not edit.\n"),
                "../src/lib/bindings.ts",
            )
            .unwrap();
    }
}
