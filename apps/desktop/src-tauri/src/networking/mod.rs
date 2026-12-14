use std::{net::SocketAddr, sync::Arc, time::Duration};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    time::timeout,
};

use crate::{
    discovery::ADVERTISED_PORT,
    security::{
        self, DeviceIdentity, PairingRequest, PairingResponse, PairingSessions, PeerIdentity,
        PendingPairingView,
    },
};

const PAIRING_MESSAGE_LIMIT: usize = 16 * 1024;
const PAIRING_TIMEOUT: Duration = Duration::from_secs(10);
pub const PAIRING_REQUEST_EVENT: &str = "security://pairing-request";

#[derive(Serialize, Deserialize)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
enum PairingFrame {
    Request(PairingRequest),
    Response(PairingResponse),
}

pub async fn start_pairing(
    host: &str,
    port: u16,
    identity: &DeviceIdentity,
    device_name: &str,
) -> Result<(PeerIdentity, String), String> {
    timeout(PAIRING_TIMEOUT, async {
        let mut stream = TcpStream::connect((host, port))
            .await
            .map_err(|error| format!("could not connect to pairing peer: {error}"))?;
        let handshake = security::create_initiator_handshake(identity, device_name)
            .map_err(|error| error.to_string())?;
        write_frame(
            &mut stream,
            &PairingFrame::Request(handshake.request().clone()),
        )
        .await?;
        let response = match read_frame(&mut stream).await? {
            PairingFrame::Response(response) => response,
            PairingFrame::Request(_) => {
                return Err("peer sent a pairing request instead of a response".to_string());
            }
        };
        handshake
            .finish(&response)
            .map_err(|error| format!("pairing handshake verification failed: {error}"))
    })
    .await
    .map_err(|_| "pairing handshake timed out".to_string())?
}

pub fn start_pairing_listener(
    app: AppHandle,
    identity: Arc<DeviceIdentity>,
    device_name: String,
    sessions: PairingSessions,
) -> Result<(), std::io::Error> {
    let address = SocketAddr::from(([0, 0, 0, 0], ADVERTISED_PORT));
    let listener = tauri::async_runtime::block_on(TcpListener::bind(address))?;

    tauri::async_runtime::spawn(async move {
        loop {
            match listener.accept().await {
                Ok((stream, _address)) => {
                    let app = app.clone();
                    let identity = identity.clone();
                    let device_name = device_name.clone();
                    let sessions = sessions.clone();
                    tauri::async_runtime::spawn(async move {
                        if let Err(error) =
                            receive_pairing_request(stream, app, identity, device_name, sessions)
                                .await
                        {
                            tracing::warn!(%error, "Rejected incoming pairing request");
                        }
                    });
                }
                Err(error) => {
                    tracing::error!(%error, "Pairing listener accept failed");
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
            }
        }
    });

    Ok(())
}

async fn receive_pairing_request(
    mut stream: TcpStream,
    app: AppHandle,
    identity: Arc<DeviceIdentity>,
    device_name: String,
    sessions: PairingSessions,
) -> Result<(), String> {
    timeout(PAIRING_TIMEOUT, async {
        let request = match read_frame(&mut stream).await? {
            PairingFrame::Request(request) => request,
            PairingFrame::Response(_) => {
                return Err("peer sent a pairing response before a request".to_string());
            }
        };
        let (response, peer, verification_code) =
            security::accept_initiator_handshake(&identity, &device_name, &request)
                .map_err(|error| format!("pairing request verification failed: {error}"))?;
        write_frame(&mut stream, &PairingFrame::Response(response)).await?;
        let pending = sessions.insert(peer, verification_code)?;
        emit_pairing_request(&app, &pending);
        Ok(())
    })
    .await
    .map_err(|_| "incoming pairing request timed out".to_string())?
}

fn emit_pairing_request(app: &AppHandle, request: &PendingPairingView) {
    if let Err(error) = app.emit(PAIRING_REQUEST_EVENT, request) {
        tracing::error!(%error, "Failed to emit incoming pairing request");
    }
}

async fn write_frame(stream: &mut TcpStream, frame: &PairingFrame) -> Result<(), String> {
    let payload = serde_json::to_vec(frame)
        .map_err(|error| format!("could not encode pairing message: {error}"))?;
    if payload.len() > PAIRING_MESSAGE_LIMIT {
        return Err("pairing message exceeds the protocol size limit".to_string());
    }
    let length = u32::try_from(payload.len())
        .map_err(|_| "pairing message length is invalid".to_string())?;
    stream
        .write_u32(length)
        .await
        .map_err(|error| format!("could not send pairing message: {error}"))?;
    stream
        .write_all(&payload)
        .await
        .map_err(|error| format!("could not send pairing message: {error}"))
}

async fn read_frame(stream: &mut TcpStream) -> Result<PairingFrame, String> {
    let length = stream
        .read_u32()
        .await
        .map_err(|error| format!("could not read pairing message length: {error}"))?
        as usize;
    if length == 0 || length > PAIRING_MESSAGE_LIMIT {
        return Err("pairing message length is outside the protocol limit".to_string());
    }

    let mut payload = vec![0u8; length];
    stream
        .read_exact(&mut payload)
        .await
        .map_err(|error| format!("could not read pairing message: {error}"))?;
    serde_json::from_slice(&payload)
        .map_err(|error| format!("pairing message does not match the protocol: {error}"))
}
