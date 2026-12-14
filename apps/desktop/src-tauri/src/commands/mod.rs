use std::{path::PathBuf, sync::Arc};

use serde::Serialize;
use tauri::State;

use crate::{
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
}

impl AppState {
    pub fn new(database_path: PathBuf, identity: Arc<DeviceIdentity>) -> Self {
        Self {
            database_path,
            identity,
            pairing_sessions: PairingSessions::default(),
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
}

#[derive(Serialize)]
pub struct ReadinessStatus {
    pub ready: bool,
    pub database: &'static str,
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
