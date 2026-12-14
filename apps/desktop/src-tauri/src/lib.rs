pub mod commands;
pub mod discovery;
pub mod networking;
pub mod security;
pub mod storage;
pub mod transfer;

// Learn more about Tauri commands at https://tauri.app/develop/calling-rust/
#[tauri::command]
fn greet(name: &str) -> String {
    format!("Hello, {}! You've been greeted from Rust!", name)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            use tauri::Manager;

            let database_path = app.path().app_data_dir()?.join("dropzone.sqlite3");
            storage::initialize_database(&database_path)?;
            let identity = std::sync::Arc::new(
                security::load_or_create_identity().map_err(std::io::Error::other)?,
            );

            let application_state = commands::AppState::new(database_path, identity.clone());
            let pairing_sessions = application_state.pairing_sessions();
            if !app.manage(application_state) {
                return Err(std::io::Error::other("failed to register application state").into());
            }

            let discovery_state = discovery::DiscoveryState::default();
            if !app.manage(discovery_state.clone()) {
                return Err(std::io::Error::other("failed to register discovery state").into());
            }
            networking::start_pairing_listener(
                app.handle().clone(),
                identity.clone(),
                security::local_device_name(),
                pairing_sessions,
            )?;
            discovery::start(
                app.handle().clone(),
                discovery_state,
                identity.device_id.clone(),
            )?;

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            greet,
            commands::check_app_ready,
            commands::get_local_identity,
            commands::start_pairing,
            commands::list_pending_pairings,
            commands::confirm_pairing,
            commands::list_trusted_devices,
            commands::revoke_trusted_device,
            discovery::get_discovered_devices
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
