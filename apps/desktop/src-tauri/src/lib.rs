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

            if !app.manage(commands::AppState::new(database_path)) {
                return Err(std::io::Error::other("failed to register application state").into());
            }

            let discovery_state = discovery::DiscoveryState::default();
            if !app.manage(discovery_state.clone()) {
                return Err(std::io::Error::other("failed to register discovery state").into());
            }
            discovery::start(app.handle().clone(), discovery_state)?;

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            greet,
            commands::check_app_ready,
            discovery::get_discovered_devices
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
