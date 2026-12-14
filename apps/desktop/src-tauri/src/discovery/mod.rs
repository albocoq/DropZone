use std::{
    collections::HashMap,
    sync::{Arc, RwLock},
    thread,
};

use mdns_sd::{ResolvedService, ServiceDaemon, ServiceEvent, ServiceInfo};
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

const SERVICE_TYPE: &str = "_dropzone._tcp.local.";
const DEVICES_UPDATED_EVENT: &str = "discovery://devices-updated";
pub const DEFAULT_ADVERTISED_PORT: u16 = 53317;

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredDevice {
    pub id: String,
    pub display_name: String,
    pub os: String,
    pub ip: String,
    pub port: u16,
    pub tls_fingerprint: Option<String>,
}

#[derive(Clone, Default)]
pub struct DiscoveryState {
    devices: Arc<RwLock<HashMap<String, DiscoveredDevice>>>,
}

impl DiscoveryState {
    pub fn snapshot(&self) -> Result<Vec<DiscoveredDevice>, String> {
        let devices = self
            .devices
            .read()
            .map_err(|_| "discovery device list lock is poisoned".to_string())?;
        let mut snapshot: Vec<_> = devices.values().cloned().collect();
        snapshot.sort_by(|left, right| left.id.cmp(&right.id));
        Ok(snapshot)
    }
}

#[tauri::command]
pub fn get_discovered_devices(
    state: State<'_, DiscoveryState>,
) -> Result<Vec<DiscoveredDevice>, String> {
    state.snapshot()
}

pub fn start(
    app: AppHandle,
    state: DiscoveryState,
    device_id: String,
    pairing_port: u16,
    tls_fingerprint: String,
) -> Result<(), Box<dyn std::error::Error>> {
    let daemon = ServiceDaemon::new()?;
    let display_name = crate::security::local_device_name();
    let os = local_os();
    let short_device_id: String = device_id.chars().take(12).collect();
    let host_name = format!("dropzone-{short_device_id}.local.");
    let instance_name = format!("DROPZONE-{short_device_id}");
    let properties = [
        ("id", device_id.as_str()),
        ("displayName", display_name.as_str()),
        ("os", os),
        ("tlsFingerprint", tls_fingerprint.as_str()),
    ];
    let service = ServiceInfo::new(
        SERVICE_TYPE,
        &instance_name,
        &host_name,
        (),
        pairing_port,
        &properties[..],
    )?
    .enable_addr_auto();

    daemon.register(service)?;
    let events = daemon.browse(SERVICE_TYPE)?;

    thread::Builder::new()
        .name("dropzone-mdns-discovery".to_string())
        .spawn(move || {
            let _daemon = daemon;
            while let Ok(event) = events.recv() {
                let changed = match event {
                    ServiceEvent::ServiceResolved(service) => {
                        update_device(&state, &device_id, &service)
                    }
                    ServiceEvent::ServiceRemoved(_, fullname) => remove_device(&state, &fullname),
                    _ => false,
                };

                if changed {
                    emit_devices_updated(&app, &state);
                }
            }

            tracing::error!("mDNS discovery event channel closed");
        })?;

    Ok(())
}

fn update_device(state: &DiscoveryState, local_device_id: &str, service: &ResolvedService) -> bool {
    let (Some(id), Some(display_name), Some(os)) = (
        service.get_property_val_str("id"),
        service.get_property_val_str("displayName"),
        service.get_property_val_str("os"),
    ) else {
        tracing::warn!(fullname = %service.fullname, "Ignoring DROPZONE service with incomplete TXT metadata");
        return false;
    };

    if id.is_empty() || id == local_device_id {
        return false;
    }

    let Some(ip) = service.addresses.iter().map(ToString::to_string).min() else {
        tracing::warn!(fullname = %service.fullname, "Ignoring DROPZONE service without an IP address");
        return false;
    };

    let device = DiscoveredDevice {
        id: id.to_string(),
        display_name: display_name.to_string(),
        os: match os {
            "windows" | "macos" | "linux" => os.to_string(),
            _ => "unknown".to_string(),
        },
        ip,
        port: service.port,
        tls_fingerprint: service
            .get_property_val_str("tlsFingerprint")
            .map(str::to_string),
    };

    match state.devices.write() {
        Ok(mut devices) => {
            if devices.get(&service.fullname) == Some(&device) {
                return false;
            }
            devices.insert(service.fullname.clone(), device);
            true
        }
        Err(error) => {
            tracing::error!(%error, "Failed to update discovered device list");
            false
        }
    }
}

fn remove_device(state: &DiscoveryState, fullname: &str) -> bool {
    match state.devices.write() {
        Ok(mut devices) => devices.remove(fullname).is_some(),
        Err(error) => {
            tracing::error!(%error, "Failed to remove device from discovered device list");
            false
        }
    }
}

fn emit_devices_updated(app: &AppHandle, state: &DiscoveryState) {
    match state.snapshot() {
        Ok(devices) => {
            if let Err(error) = app.emit(DEVICES_UPDATED_EVENT, devices) {
                tracing::error!(%error, "Failed to emit discovered device update to frontend");
            }
        }
        Err(error) => tracing::error!(%error, "Failed to read discovered device list"),
    }
}

fn local_os() -> &'static str {
    match std::env::consts::OS {
        "windows" => "windows",
        "macos" => "macos",
        "linux" => "linux",
        _ => "unknown",
    }
}
