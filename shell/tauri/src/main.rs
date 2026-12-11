//! MathForge desktop app: the `app/` UI in a Tauri 2 window (WebView2 on Windows).
//!
//! The page is the same one the playground ships; it opens and saves files with the browser's
//! File System Access API, which WebView2 provides, so the shell adds no commands of its own.
//! What the shell adds is the installer and the update check (ADR-0008):
//!
//! - At start it asks GitHub Releases for `latest.json`. If a newer version is there it shows a
//!   dialog; nothing is downloaded unless the user chooses **Install**. The download's signature
//!   is checked against the public key in `tauri.conf.json` before it runs.
//! - `MATHFORGE_NO_UPDATE=1` turns the check off (no request is made at all).
//! - A failed check (offline, GitHub down) is silent: the app works the same without it.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use tauri::AppHandle;
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
use tauri_plugin_updater::UpdaterExt;

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            if update_check_enabled(std::env::var_os("MATHFORGE_NO_UPDATE").as_deref()) {
                let handle = app.handle().clone();
                // Its own thread: the dialog below blocks while it waits for the user.
                std::thread::spawn(move || {
                    if let Err(e) = tauri::async_runtime::block_on(offer_update(handle)) {
                        eprintln!("update check: {e}");
                    }
                });
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("MathForge could not start its window");
}

/// The check runs unless `MATHFORGE_NO_UPDATE` is set to something other than `0` or empty.
fn update_check_enabled(opt_out: Option<&std::ffi::OsStr>) -> bool {
    match opt_out.and_then(|v| v.to_str()) {
        None => opt_out.is_none(),
        Some(v) => v.is_empty() || v == "0",
    }
}

/// Asks for the latest release; if it is newer, offers it and installs it when the user agrees.
async fn offer_update(app: AppHandle) -> tauri_plugin_updater::Result<()> {
    let Some(update) = app.updater()?.check().await? else {
        return Ok(());
    };
    // No parent window: the dialog is not modal, so the user can save their work first.
    let install = app
        .dialog()
        .message(format!(
            "MathForge {} is available (you have {}).\n\n\
             Save your work, then choose Install: MathForge closes, installs the update and \
             opens again.",
            update.version, update.current_version
        ))
        .title("Update available")
        .kind(MessageDialogKind::Info)
        .buttons(MessageDialogButtons::OkCancelCustom(
            "Install".into(),
            "Later".into(),
        ))
        .blocking_show();
    if !install {
        return Ok(());
    }
    update.download_and_install(|_, _| {}, || {}).await?;
    app.restart();
}

#[cfg(test)]
mod tests {
    use super::update_check_enabled;
    use std::ffi::OsStr;

    #[test]
    fn opt_out() {
        assert!(update_check_enabled(None));
        assert!(update_check_enabled(Some(OsStr::new(""))));
        assert!(update_check_enabled(Some(OsStr::new("0"))));
        assert!(!update_check_enabled(Some(OsStr::new("1"))));
        assert!(!update_check_enabled(Some(OsStr::new("yes"))));
    }
}
