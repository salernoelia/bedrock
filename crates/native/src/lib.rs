//! Native behaviour the web layer cannot get right on its own. On iOS: the webview never scrolls or
//! bounces as a whole (views scroll themselves), and the keyboard's height and animation reach CSS
//! as `--keyboard-height` / `--keyboard-duration` instead of WebKit shifting the page.

use tauri::Runtime;
use tauri::plugin::{Builder, TauriPlugin};

#[cfg(target_os = "ios")]
tauri::ios_plugin_binding!(init_plugin_bedrock_native);

pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("bedrock-native")
        .setup(|_app, _api| {
            #[cfg(target_os = "ios")]
            _api.register_ios_plugin(init_plugin_bedrock_native)?;
            Ok(())
        })
        .build()
}
