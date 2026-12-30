pub mod auth;
pub mod codex_config;
pub mod commands;
pub mod installer;
pub mod mirror;
pub mod types;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            commands::get_relay_status,
            commands::get_app_snapshot,
            commands::login,
            commands::send_email_code,
            commands::register,
            commands::logout,
            commands::redeem_code,
            commands::open_web_topup,
            commands::install_and_configure_codex,
            commands::sync_api_key_only,
            commands::test_connectivity,
            commands::restore_codex_backup,
            commands::launch_codex,
        ])
        .run(tauri::generate_context!())
        .expect("error while running xygate desktop");
}
