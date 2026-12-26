//! MiroGlide backend. One folder per feature under `src-tauri/src/`, thin command wrappers
//! in `commands/<feature>.rs`. See `docs/CONVENTIONS.md`.

// ===== FEATURE MODULES: add one line per feature folder (keep alphabetical) =====
pub mod adb;
pub mod apps;
pub mod captures;
pub mod commands;
pub mod desk;
pub mod desktop;
pub mod files;
pub mod games;
pub mod glide;
pub mod mirror;
pub mod notifications;
pub mod phone;
pub mod phone_link;
pub mod scrcpy_gate;
pub mod settings;
pub mod sound;
pub mod startup;
pub mod system;
pub mod tools;
pub mod tray;
pub mod wireless;
pub mod xpad;
// ===== END FEATURE MODULES =====

use tauri::{Manager, WindowEvent};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // First, so a second start only brings the running app forward.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| tray::show_window(app)))
        .on_window_event(|window, event| {
            // Closing the window keeps MiroGlide in the tray. "Quit" is in the tray menu.
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                if desk::is_desk(window.label()) {
                    return desk::close(window.app_handle());
                }
                let _ = window.hide();
                startup::explain_tray_once(window.app_handle());
            }
        })
        .setup(|app| {
            let config_dir = app.path().app_config_dir()?;
            app.manage(settings::SettingsStore::load(
                config_dir.join("settings.json"),
            ));
            desktop::leftover::init(&config_dir);
            // Automatic Wi-Fi (Connect section): load wireless.json, start the background loop.
            wireless::init(config_dir.join("wireless.json"));
            wireless::auto::spawn();
            tray::init(app)?;
            notifications::init(app.handle());
            phone_link::init(app.handle());
            games::init(app.handle());
            xpad::init();
            if !std::env::args().any(|a| a == tray::HIDDEN_FLAG) {
                tray::show_window(app.handle());
            }
            tauri::async_runtime::spawn(startup::refresh());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            // ===== COMMAND REGISTRATION: add `commands::<feature>::<command>,` lines =====
            // adb
            commands::adb::adb_info,
            commands::adb::list_devices,
            // apps
            commands::apps::apps_export_apk,
            commands::apps::apps_force_stop,
            commands::apps::apps_icons,
            commands::apps::apps_install,
            commands::apps::apps_list,
            commands::apps::apps_open_info,
            commands::apps::apps_show_in_folder,
            commands::apps::apps_uninstall,
            // captures
            commands::captures::captures_list,
            commands::captures::captures_open,
            commands::captures::captures_open_folder,
            commands::captures::captures_read,
            commands::captures::captures_record_start,
            commands::captures::captures_record_status,
            commands::captures::captures_record_stop,
            commands::captures::captures_reveal,
            commands::captures::captures_screenshot,
            // desk
            commands::desk::desk_close,
            commands::desk::desk_copy_home_screen,
            commands::desk::desk_open,
            commands::desk::desk_preview,
            commands::desk::desk_preview_hide,
            commands::desk::desk_preview_show,
            commands::desk::desk_set_wallpaper,
            commands::desk::desk_show_panels,
            commands::desk::desk_wallpaper,
            commands::desk::desk_widget_kinds,
            commands::desk::desk_widget_tap,
            commands::desk::desk_widgets,
            // desktop
            commands::desktop::desktop_cascade,
            commands::desktop::desktop_close,
            commands::desktop::desktop_close_all,
            commands::desktop::desktop_focus,
            commands::desktop::desktop_forget_sizes,
            commands::desktop::desktop_keyboard_on_main,
            commands::desktop::desktop_list,
            commands::desktop::desktop_minimize,
            commands::desktop::desktop_open,
            commands::desktop::desktop_set_shape,
            commands::desktop::desktop_shape,
            commands::desktop::desktop_snap,
            commands::desktop::desktop_tile,
            // files
            commands::files::files_cancel_transfer,
            commands::files::files_clear_transfers,
            commands::files::files_delete,
            commands::files::files_download,
            commands::files::files_folder_sizes,
            commands::files::files_list,
            commands::files::files_make_folder,
            commands::files::files_open_downloads,
            commands::files::files_rename,
            commands::files::files_reveal_download,
            commands::files::files_transfers,
            commands::files::files_upload,
            commands::files::photos_full,
            commands::files::photos_list,
            commands::files::photos_thumbnail,
            // glide
            commands::glide::glide_release,
            commands::glide::glide_setup_phone,
            commands::glide::glide_setup_status,
            commands::glide::glide_start,
            commands::glide::glide_status,
            commands::glide::glide_stop,
            // mirror
            commands::mirror::mirror_start,
            commands::mirror::mirror_status,
            commands::mirror::mirror_stop,
            // notifications
            commands::notifications::notifications_call,
            commands::notifications::notifications_dismiss,
            commands::notifications::notifications_mark_read,
            commands::notifications::notifications_open,
            commands::notifications::notifications_reply,
            commands::notifications::notifications_retry,
            commands::notifications::notifications_state,
            // phone
            commands::phone::phone_status,
            // settings
            commands::settings::settings_get_all,
            commands::settings::settings_set,
            // sound
            commands::sound::sound_media,
            commands::sound::sound_set_app_volume,
            commands::sound::sound_set_volume,
            commands::sound::sound_state,
            // startup
            commands::startup::startup_get,
            commands::startup::startup_set,
            // tools
            commands::tools::tools_control_state,
            commands::tools::tools_logcat_clear,
            commands::tools::tools_logcat_start,
            commands::tools::tools_logcat_stop,
            commands::tools::tools_package_details,
            commands::tools::tools_packages,
            commands::tools::tools_phone_action,
            commands::tools::tools_processes,
            commands::tools::tools_run_step,
            commands::tools::tools_save_text,
            commands::tools::tools_set_toggle,
            commands::tools::tools_shell,
            // games
            commands::games::games_accept_risk,
            commands::games::games_keyboard,
            commands::games::games_list,
            commands::games::games_map_set,
            commands::games::games_picture,
            commands::games::games_set,
            commands::games::games_status,
            // wireless
            commands::wireless::auto_wifi_set_enabled,
            commands::wireless::auto_wifi_status,
            commands::wireless::auto_wifi_turn_off,
            commands::wireless::wireless_connect,
            commands::wireless::wireless_disconnect,
            commands::wireless::wireless_forget,
            commands::wireless::wireless_pair,
            commands::wireless::wireless_saved,
            commands::wireless::wireless_scan,
            // xpad
            commands::xpad::xpad_games_add,
            commands::xpad::xpad_games_remove,
            commands::xpad::xpad_open_download_page,
            commands::xpad::xpad_set_enabled,
            commands::xpad::xpad_status,
            // ===== END COMMAND REGISTRATION =====
        ])
        .run(tauri::generate_context!())
        .expect("error while running MiroGlide");
}
