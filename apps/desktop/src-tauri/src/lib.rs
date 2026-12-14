pub mod commands;
pub mod discovery;
pub mod networking;
pub mod security;
pub mod storage;
pub mod transfer;

use std::path::PathBuf;

// Learn more about Tauri commands at https://tauri.app/develop/calling-rust/
#[tauri::command]
fn greet(name: &str) -> String {
    format!("Hello, {}! You've been greeted from Rust!", name)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            use tauri::Manager;

            let profile = match std::env::var("DROPZONE_PROFILE") {
                Ok(profile)
                    if !profile.is_empty()
                        && profile
                            .bytes()
                            .all(|byte| byte.is_ascii_alphanumeric() || b"_-".contains(&byte)) =>
                {
                    Some(profile)
                }
                Ok(_) => {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::InvalidInput,
                        "DROPZONE_PROFILE must contain only letters, digits, `_` or `-`",
                    )
                    .into());
                }
                Err(std::env::VarError::NotPresent) => None,
                Err(error) => return Err(std::io::Error::other(error).into()),
            };
            let pairing_port = match std::env::var("DROPZONE_PAIRING_PORT") {
                Ok(port) => port
                    .parse::<u16>()
                    .ok()
                    .filter(|port| *port > 0)
                    .ok_or_else(|| {
                        std::io::Error::new(
                            std::io::ErrorKind::InvalidInput,
                            "DROPZONE_PAIRING_PORT must be a non-zero TCP port",
                        )
                    })?,
                Err(std::env::VarError::NotPresent) => discovery::DEFAULT_ADVERTISED_PORT,
                Err(error) => return Err(std::io::Error::other(error).into()),
            };
            let database_file = profile
                .as_ref()
                .map(|profile| format!("dropzone-{profile}.sqlite3"))
                .unwrap_or_else(|| "dropzone.sqlite3".to_string());
            let database_path = app.path().app_data_dir()?.join(database_file);
            storage::initialize_database(&database_path)?;
            let identity = std::sync::Arc::new(
                security::load_or_create_identity(profile.as_deref())
                    .map_err(std::io::Error::other)?,
            );
            let (transfer_tls_acceptor, tls_fingerprint) =
                networking::create_transfer_tls_acceptor().map_err(std::io::Error::other)?;

            let received_files_dir = app.path().app_data_dir()?.join("received-files");
            std::fs::create_dir_all(&received_files_dir)?;
            let default_destination = std::fs::canonicalize(&received_files_dir)?;
            let destination_dir = match storage::get_setting(&database_path, "receive_destination")?
            {
                Some(path) => {
                    let path = PathBuf::from(path);
                    let resolved = std::fs::canonicalize(&path).map_err(|error| {
                        std::io::Error::new(
                            std::io::ErrorKind::InvalidInput,
                            format!("configured receive directory is unavailable: {error}"),
                        )
                    })?;
                    if !resolved.is_dir() {
                        return Err(std::io::Error::new(
                            std::io::ErrorKind::InvalidInput,
                            "configured receive destination is not a directory",
                        )
                        .into());
                    }
                    resolved
                }
                None => {
                    storage::set_setting(
                        &database_path,
                        "receive_destination",
                        &default_destination.to_string_lossy(),
                    )?;
                    default_destination
                }
            };
            let receiving_enabled = match storage::get_setting(&database_path, "receiving_enabled")?
            {
                Some(value) => value.parse::<bool>().map_err(|error| {
                    std::io::Error::new(
                        std::io::ErrorKind::InvalidData,
                        format!("configured receive mode is invalid: {error}"),
                    )
                })?,
                None => {
                    storage::set_setting(&database_path, "receiving_enabled", "true")?;
                    true
                }
            };
            let auto_accept_trusted =
                match storage::get_setting(&database_path, "auto_accept_trusted")? {
                    Some(value) => value.parse::<bool>().map_err(|error| {
                        std::io::Error::new(
                            std::io::ErrorKind::InvalidData,
                            format!("configured trusted-device acceptance is invalid: {error}"),
                        )
                    })?,
                    None => {
                        storage::set_setting(&database_path, "auto_accept_trusted", "false")?;
                        false
                    }
                };
            let trusted_public_key_database_path = database_path.clone();
            let trusted_public_key_lookup: networking::TrustedPublicKeyLookup =
                std::sync::Arc::new(move |device_id| {
                    storage::get_trusted_device_identity(
                        &trusted_public_key_database_path,
                        device_id,
                    )
                    .map(|identity| {
                        identity.map(|identity| networking::TrustedTransferSender {
                            device_name: identity.device_name,
                            public_key: identity.public_key,
                        })
                    })
                    .map_err(|error| error.to_string())
                });
            let application_state = commands::AppState::new(
                database_path,
                identity.clone(),
                networking::ReceiveSettings {
                    destination_dir,
                    receiving_enabled,
                    auto_accept_trusted,
                },
            );
            let pairing_sessions = application_state.pairing_sessions();
            let incoming_transfers = application_state.incoming_transfers();
            let receive_settings = application_state.receive_settings();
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
                pairing_port,
                transfer_tls_acceptor,
                receive_settings,
                incoming_transfers,
                trusted_public_key_lookup,
            )?;
            discovery::start(
                app.handle().clone(),
                discovery_state,
                identity.device_id.clone(),
                pairing_port,
                tls_fingerprint,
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
            commands::get_receive_settings,
            commands::set_receive_directory,
            commands::set_receiving_enabled,
            commands::set_auto_accept_trusted,
            commands::start_file_transfers,
            commands::list_pending_incoming_transfers,
            commands::accept_incoming_transfer,
            commands::reject_incoming_transfer,
            discovery::get_discovered_devices
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
