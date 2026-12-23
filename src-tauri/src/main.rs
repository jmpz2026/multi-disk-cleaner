#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ai;
mod commands;
mod shell;
mod update;

use tauri::{Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};

fn main() {
    // The scanner starts this same program again as administrator, only to read the volume.
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == mdc_scanner::helper::ARG) {
        std::process::exit(mdc_scanner::helper::run(&args[1..]));
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(commands::App::default())
        .manage(update::Updates::default())
        .invoke_handler(tauri::generate_handler![
            commands::drives,
            commands::scan,
            commands::scan_progress,
            commands::cancel_scan,
            commands::summary,
            commands::children,
            commands::detail,
            commands::treemap,
            commands::groups,
            commands::items,
            commands::safe_ids,
            commands::prepare,
            commands::clean,
            commands::clean_progress,
            commands::cancel_clean,
            commands::open_bin,
            commands::reveal,
            commands::history,
            commands::changes,
            commands::clear_history,
            commands::find_duplicates,
            commands::duplicates_progress,
            commands::cancel_duplicates,
            commands::duplicates,
            ai::ai_settings,
            ai::ai_models,
            ai::ai_save,
            ai::ai_estimate,
            ai::ai_analyze,
            ai::ai_progress,
            ai::ai_cancel,
            ai::ai_advice,
            ai::chat_status,
            ai::chat_accept,
            ai::chat_ask,
            update::update_status,
            update::update_auto,
            update::update_check,
            update::update_progress,
            update::update_install,
        ])
        .setup(|app| {
            WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
                .title("Multi Disk Cleaner")
                .inner_size(1366.0, 820.0)
                .min_inner_size(480.0, 560.0)
                // Only our own pages. A file name can never take the window somewhere else.
                .on_navigation(|url| {
                    url.scheme() == "tauri"
                        || url.host_str() == Some("tauri.localhost")
                        || cfg!(debug_assertions) && url.host_str() == Some("localhost")
                })
                .build()?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                // Closing halfway would lose the result of the item in progress.
                if window.state::<commands::App>().cleaning() {
                    api.prevent_close();
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("the window could not start");
}
