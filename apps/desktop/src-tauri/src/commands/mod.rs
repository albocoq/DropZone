use std::{
    path::PathBuf,
    sync::{Arc, RwLock},
};

use serde::Serialize;
use tauri::{AppHandle, State};

use crate::{
    discovery::DiscoveryState,
    networking,
    security::{
        DeviceIdentity, DeviceIdentityView, PairingSessions, PendingPairingView, local_device_name,
    },
    storage::{self, TrustedDevice},
};

#[derive(Clone)]
pub struct AppState {
    database_path: PathBuf,
    identity: Arc<DeviceIdentity>,
    pairing_sessions: PairingSessions,
    incoming_transfers: networking::IncomingTransfers,
    receive_settings: Arc<RwLock<networking::ReceiveSettings>>,
}

impl AppState {
    pub fn new(
        database_path: PathBuf,
        identity: Arc<DeviceIdentity>,
        receive_settings: networking::ReceiveSettings,
    ) -> Self {
        Self {
            database_path,
            identity,
            pairing_sessions: PairingSessions::default(),
            incoming_transfers: networking::IncomingTransfers::default(),
            receive_settings: Arc::new(RwLock::new(receive_settings)),
        }
    }

    fn database_path(&self) -> &std::path::Path {
        &self.database_path
    }

    pub fn identity(&self) -> Arc<DeviceIdentity> {
        Arc::clone(&self.identity)
    }

    pub fn pairing_sessions(&self) -> PairingSessions {
        self.pairing_sessions.clone()
    }

    pub fn incoming_transfers(&self) -> networking::IncomingTransfers {
        self.incoming_transfers.clone()
    }

    pub fn receive_settings(&self) -> Arc<RwLock<networking::ReceiveSettings>> {
        self.receive_settings.clone()
    }
}

#[derive(Serialize)]
pub struct ReadinessStatus {
    pub ready: bool,
    pub database: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReceiveSettingsView {
    destination_dir: String,
    receiving_enabled: bool,
    auto_accept_trusted: bool,
}

impl From<&networking::ReceiveSettings> for ReceiveSettingsView {
    fn from(settings: &networking::ReceiveSettings) -> Self {
        Self {
            destination_dir: settings.destination_dir.to_string_lossy().into_owned(),
            receiving_enabled: settings.receiving_enabled,
            auto_accept_trusted: settings.auto_accept_trusted,
        }
    }
}

#[tauri::command]
pub fn check_app_ready(state: State<'_, AppState>) -> Result<ReadinessStatus, String> {
    storage::check_database(state.database_path()).map_err(|error| error.to_string())?;

    Ok(ReadinessStatus {
        ready: true,
        database: "ok",
    })
}

#[tauri::command]
pub fn get_local_identity(state: State<'_, AppState>) -> DeviceIdentityView {
    state.identity.view()
}

#[tauri::command]
pub async fn start_pairing(
    host: String,
    port: u16,
    state: State<'_, AppState>,
) -> Result<PendingPairingView, String> {
    if host.trim().is_empty() || port == 0 {
        return Err("pairing host and port are required".to_string());
    }
    let identity = state.identity();
    let sessions = state.pairing_sessions();
    let (peer, verification_code) =
        networking::start_pairing(&host, port, &identity, &local_device_name()).await?;
    sessions.insert(peer, verification_code)
}

#[tauri::command]
pub fn list_pending_pairings(
    state: State<'_, AppState>,
) -> Result<Vec<PendingPairingView>, String> {
    state.pairing_sessions.list()
}

#[tauri::command]
pub fn confirm_pairing(
    device_id: String,
    verification_code: String,
    state: State<'_, AppState>,
) -> Result<TrustedDevice, String> {
    let sessions = state.pairing_sessions();
    let pending = sessions.get(&device_id)?;
    if !pending.is_valid_code(&verification_code) {
        return Err("verification code is invalid or has expired".to_string());
    }

    let peer = pending.peer();
    storage::add_trusted_device(
        state.database_path(),
        &peer.device_id,
        &peer.device_name,
        &peer.public_key,
    )
    .map_err(|error| error.to_string())?;
    sessions.remove(&device_id)?;
    storage::list_trusted_devices(state.database_path())
        .map_err(|error| error.to_string())?
        .into_iter()
        .find(|trusted_device| trusted_device.device_id == device_id)
        .ok_or_else(|| "trusted device was saved but could not be loaded".to_string())
}

#[tauri::command]
pub fn list_trusted_devices(state: State<'_, AppState>) -> Result<Vec<TrustedDevice>, String> {
    storage::list_trusted_devices(state.database_path()).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn revoke_trusted_device(device_id: String, state: State<'_, AppState>) -> Result<(), String> {
    storage::revoke_trusted_device(state.database_path(), &device_id)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn get_receive_settings(state: State<'_, AppState>) -> Result<ReceiveSettingsView, String> {
    let settings = state
        .receive_settings
        .read()
        .map_err(|_| "receive settings lock is poisoned".to_string())?;
    Ok(ReceiveSettingsView::from(&*settings))
}

#[tauri::command]
pub fn set_receive_directory(
    destination_dir: String,
    state: State<'_, AppState>,
) -> Result<ReceiveSettingsView, String> {
    let directory = std::fs::canonicalize(&destination_dir)
        .map_err(|error| format!("could not resolve receive directory: {error}"))?;
    if !directory
        .metadata()
        .map_err(|error| format!("could not inspect receive directory: {error}"))?
        .is_dir()
    {
        return Err("receive destination must be a directory".to_string());
    }
    let mut settings = state
        .receive_settings
        .write()
        .map_err(|_| "receive settings lock is poisoned".to_string())?;
    let directory_string = directory.to_string_lossy().into_owned();
    storage::set_setting(
        state.database_path(),
        "receive_destination",
        &directory_string,
    )
    .map_err(|error| error.to_string())?;

    settings.destination_dir = directory;
    Ok(ReceiveSettingsView::from(&*settings))
}

#[tauri::command]
pub fn set_receiving_enabled(
    enabled: bool,
    state: State<'_, AppState>,
) -> Result<ReceiveSettingsView, String> {
    let mut settings = state
        .receive_settings
        .write()
        .map_err(|_| "receive settings lock is poisoned".to_string())?;
    storage::set_setting(
        state.database_path(),
        "receiving_enabled",
        if enabled { "true" } else { "false" },
    )
    .map_err(|error| error.to_string())?;

    settings.receiving_enabled = enabled;
    Ok(ReceiveSettingsView::from(&*settings))
}

#[tauri::command]
pub fn set_auto_accept_trusted(
    enabled: bool,
    state: State<'_, AppState>,
) -> Result<ReceiveSettingsView, String> {
    let mut settings = state
        .receive_settings
        .write()
        .map_err(|_| "receive settings lock is poisoned".to_string())?;
    storage::set_setting(
        state.database_path(),
        "auto_accept_trusted",
        if enabled { "true" } else { "false" },
    )
    .map_err(|error| error.to_string())?;

    settings.auto_accept_trusted = enabled;
    Ok(ReceiveSettingsView::from(&*settings))
}

#[tauri::command]
pub async fn start_file_transfers(
    device_id: String,
    paths: Vec<String>,
    app: AppHandle,
    state: State<'_, AppState>,
    discovery: State<'_, DiscoveryState>,
) -> Result<Vec<String>, String> {
    if device_id.trim().is_empty() || paths.is_empty() {
        return Err("target device and at least one source file are required".to_string());
    }
    let trusted_devices =
        storage::list_trusted_devices(state.database_path()).map_err(|error| error.to_string())?;
    if !trusted_devices
        .iter()
        .any(|device| device.device_id == device_id)
    {
        return Err("file transfers are only allowed to trusted devices".to_string());
    }

    let target = discovery
        .snapshot()?
        .into_iter()
        .find(|device| device.id == device_id)
        .ok_or_else(|| "target device is no longer available on the LAN".to_string())?;
    let tls_fingerprint = target
        .tls_fingerprint
        .ok_or_else(|| "target device does not advertise a TLS fingerprint".to_string())?;
    let paths = paths.into_iter().map(PathBuf::from).collect();

    networking::start_file_transfers(
        app,
        state.identity(),
        target.ip,
        target.port,
        tls_fingerprint,
        paths,
    )
    .await
}

#[tauri::command]
pub fn list_pending_incoming_transfers(
    state: State<'_, AppState>,
) -> Result<Vec<crate::transfer::TransferOffer>, String> {
    state.incoming_transfers.list()
}

#[tauri::command]
pub fn accept_incoming_transfer(
    transfer_id: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state.incoming_transfers.resolve(&transfer_id, true)
}

#[tauri::command]
pub fn reject_incoming_transfer(
    transfer_id: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state.incoming_transfers.resolve(&transfer_id, false)
}
