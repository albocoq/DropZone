use std::{
    collections::HashMap,
    net::SocketAddr,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, RwLock},
    time::{Duration, Instant},
};

use rcgen::generate_simple_self_signed;
use rustls::{
    ClientConfig, DigitallySignedStruct, Error as TlsError, SignatureScheme,
    client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier},
    crypto::CryptoProvider,
    pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName, UnixTime},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::oneshot,
    time::timeout,
};
use tokio_rustls::{TlsAcceptor, TlsConnector};

use crate::security::{
    self, DeviceIdentity, PairingRequest, PairingResponse, PairingSessions, PeerIdentity,
    PendingPairingView,
};

const PAIRING_MESSAGE_LIMIT: usize = 16 * 1024;
const PAIRING_TIMEOUT: Duration = Duration::from_secs(10);
const TLS_HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(15);
const TRANSFER_ACCEPTANCE_TIMEOUT: Duration = Duration::from_secs(60);
const PROGRESS_EVENT_INTERVAL: Duration = Duration::from_millis(100);
const TLS_SERVER_NAME: &str = "dropzone.local";
pub const PAIRING_REQUEST_EVENT: &str = "security://pairing-request";
pub const INCOMING_TRANSFER_EVENT: &str = "transfer://incoming-offer";
pub const TRANSFER_PROGRESS_EVENT: &str = "transfer://progress";

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferProgress {
    pub transfer_id: String,
    pub file_name: String,
    pub direction: String,
    pub status: String,
    pub percentage: f64,
    pub bytes_transferred: u64,
    pub total_bytes: u64,
    pub bytes_per_second: f64,
}

#[derive(Clone, Debug)]
pub struct ReceiveSettings {
    pub destination_dir: PathBuf,
    pub receiving_enabled: bool,
    pub auto_accept_trusted: bool,
}

#[derive(Clone, Debug)]
pub struct TrustedTransferSender {
    pub device_name: String,
    pub public_key: String,
}

pub type TrustedPublicKeyLookup =
    Arc<dyn Fn(&str) -> Result<Option<TrustedTransferSender>, String> + Send + Sync>;

#[derive(Clone, Default)]
pub struct IncomingTransfers {
    pending: Arc<Mutex<HashMap<String, PendingTransfer>>>,
}

struct PendingTransfer {
    offer: crate::transfer::TransferOffer,
    decision: oneshot::Sender<bool>,
}

impl IncomingTransfers {
    pub fn register(
        &self,
        offer: crate::transfer::TransferOffer,
    ) -> Result<oneshot::Receiver<bool>, String> {
        let (decision, receiver) = oneshot::channel();
        let mut pending = self
            .pending
            .lock()
            .map_err(|_| "incoming transfer lock is poisoned".to_string())?;
        if pending.contains_key(&offer.transfer_id) {
            return Err("incoming transfer ID is already pending".to_string());
        }
        pending.insert(
            offer.transfer_id.clone(),
            PendingTransfer { offer, decision },
        );
        Ok(receiver)
    }

    pub fn list(&self) -> Result<Vec<crate::transfer::TransferOffer>, String> {
        let pending = self
            .pending
            .lock()
            .map_err(|_| "incoming transfer lock is poisoned".to_string())?;
        let mut offers: Vec<_> = pending.values().map(|item| item.offer.clone()).collect();
        offers.sort_by(|left, right| left.transfer_id.cmp(&right.transfer_id));
        Ok(offers)
    }

    pub fn resolve(&self, transfer_id: &str, accept: bool) -> Result<(), String> {
        let pending = self
            .pending
            .lock()
            .map_err(|_| "incoming transfer lock is poisoned".to_string())?
            .remove(transfer_id)
            .ok_or_else(|| "incoming transfer was not found or has expired".to_string())?;
        pending
            .decision
            .send(accept)
            .map_err(|_| "incoming transfer is no longer waiting for a decision".to_string())
    }

    fn remove(&self, transfer_id: &str) -> Result<(), String> {
        self.pending
            .lock()
            .map_err(|_| "incoming transfer lock is poisoned".to_string())?
            .remove(transfer_id);
        Ok(())
    }
}

#[allow(deprecated)]
fn tls_crypto_provider() -> Arc<CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
enum PairingFrame {
    Request(PairingRequest),
    Response(PairingResponse),
}

#[derive(Debug)]
struct PinnedCertificateVerifier {
    fingerprint: [u8; 32],
    provider: Arc<CryptoProvider>,
}

impl ServerCertVerifier for PinnedCertificateVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, TlsError> {
        let actual: [u8; 32] = Sha256::digest(end_entity.as_ref()).into();
        if actual == self.fingerprint {
            Ok(ServerCertVerified::assertion())
        } else {
            Err(TlsError::InvalidCertificate(
                rustls::CertificateError::ApplicationVerificationFailure,
            ))
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, TlsError> {
        rustls::crypto::verify_tls12_signature(
            message,
            certificate,
            signature,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, TlsError> {
        rustls::crypto::verify_tls13_signature(
            message,
            certificate,
            signature,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

pub fn create_transfer_tls_acceptor() -> Result<(TlsAcceptor, String), String> {
    let certified_key = generate_simple_self_signed(vec![TLS_SERVER_NAME.to_string()])
        .map_err(|error| format!("could not create transfer TLS certificate: {error}"))?;
    let certificate = certified_key.cert.der().clone();
    let fingerprint = format!("{:x}", Sha256::digest(certificate.as_ref()));
    let private_key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(
        certified_key.key_pair.serialize_der(),
    ));
    let provider = tls_crypto_provider();
    let server_config = rustls::ServerConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13, &rustls::version::TLS12])
        .map_err(|error| format!("could not configure transfer TLS versions: {error}"))?
        .with_no_client_auth()
        .with_single_cert(vec![certificate], private_key)
        .map_err(|error| format!("could not configure transfer TLS: {error}"))?;
    Ok((TlsAcceptor::from(Arc::new(server_config)), fingerprint))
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

pub async fn start_file_transfers(
    app: AppHandle,
    identity: Arc<DeviceIdentity>,
    host: String,
    port: u16,
    tls_fingerprint: String,
    files: Vec<PathBuf>,
) -> Result<Vec<String>, String> {
    if host.trim().is_empty() || port == 0 {
        return Err("transfer host and port are required".to_string());
    }
    decode_fingerprint(&tls_fingerprint)?;
    if files.is_empty() {
        return Err("at least one file is required".to_string());
    }

    let mut validated_files = Vec::with_capacity(files.len());
    for path in files {
        let metadata = tokio::fs::metadata(&path).await.map_err(|error| {
            format!("could not inspect source file {}: {error}", path.display())
        })?;
        if !metadata.is_file() {
            return Err(format!(
                "source path is not a regular file: {}",
                path.display()
            ));
        }
        let file_name = path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| format!("source file name is not valid UTF-8: {}", path.display()))?
            .to_string();
        validated_files.push((path, file_name, metadata.len()));
    }

    let mut transfers = Vec::with_capacity(validated_files.len());
    for (path, file_name, total_bytes) in validated_files {
        let transfer_id = uuid::Uuid::new_v4().to_string();
        emit_transfer_progress(
            &app,
            &transfer_id,
            &file_name,
            "outgoing",
            "queued",
            0,
            total_bytes,
            0.0,
            0.0,
        )?;
        transfers.push((path, transfer_id, file_name, total_bytes));
    }

    let transfer_ids = transfers
        .iter()
        .map(|(_, transfer_id, _, _)| transfer_id.clone())
        .collect();
    let transfer_app = app.clone();
    tauri::async_runtime::spawn(async move {
        for (path, transfer_id, file_name, total_bytes) in transfers {
            run_outgoing_transfer(
                &transfer_app,
                &identity,
                &host,
                port,
                &tls_fingerprint,
                &path,
                &transfer_id,
                &file_name,
                total_bytes,
            )
            .await;
        }
    });

    Ok(transfer_ids)
}

async fn run_outgoing_transfer(
    app: &AppHandle,
    identity: &DeviceIdentity,
    host: &str,
    port: u16,
    tls_fingerprint: &str,
    source: &Path,
    transfer_id: &str,
    file_name: &str,
    total_bytes: u64,
) {
    let reporter = Arc::new(Mutex::new(TransferProgressReporter::new(
        app.clone(),
        transfer_id.to_string(),
        file_name.to_string(),
        "outgoing".to_string(),
    )));
    report_shared(&reporter, "connecting", 0, total_bytes, true);

    let result = async {
        let fingerprint = decode_fingerprint(tls_fingerprint)?;
        let provider = tls_crypto_provider();
        let tls_config = ClientConfig::builder_with_provider(provider.clone())
            .with_protocol_versions(&[&rustls::version::TLS13, &rustls::version::TLS12])
            .map_err(|error| format!("could not configure transfer TLS versions: {error}"))?
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(PinnedCertificateVerifier {
                fingerprint,
                provider,
            }))
            .with_no_client_auth();
        let tcp_stream = TcpStream::connect((host, port))
            .await
            .map_err(|error| format!("could not connect to transfer peer: {error}"))?;
        let server_name = ServerName::try_from(TLS_SERVER_NAME.to_string())
            .map_err(|error| format!("invalid transfer TLS server name: {error}"))?;
        let mut tls_stream = TlsConnector::from(Arc::new(tls_config))
            .connect(server_name, tcp_stream)
            .await
            .map_err(|error| format!("transfer TLS handshake failed: {error}"))?;
        report_shared(&reporter, "preparing", 0, total_bytes, true);

        let progress_reporter = reporter.clone();
        let waiting_reporter = reporter.clone();
        crate::transfer::send_file(
            &mut tls_stream,
            source,
            transfer_id,
            identity,
            move |transferred, total| {
                report_shared(
                    &progress_reporter,
                    "transferring",
                    transferred,
                    total,
                    false,
                )
            },
            move || {
                report_shared(
                    &waiting_reporter,
                    "waiting_for_acceptance",
                    0,
                    total_bytes,
                    true,
                )
            },
        )
        .await
    }
    .await;

    match result {
        Ok(()) => finish_shared(&reporter, "completed"),
        Err(error) if error == "transfer was rejected by the receiver" => {
            finish_shared(&reporter, "rejected");
        }
        Err(error) => {
            tracing::warn!(%error, transfer_id, "Outgoing file transfer failed");
            finish_shared(&reporter, "failed");
        }
    }
}

fn finish_shared(reporter: &Arc<Mutex<TransferProgressReporter>>, status: &str) {
    match reporter.lock() {
        Ok(mut reporter) => reporter.finish(status),
        Err(error) => tracing::error!(%error, "Transfer progress lock is poisoned"),
    }
}

fn report_shared(
    reporter: &Arc<Mutex<TransferProgressReporter>>,
    status: &str,
    transferred: u64,
    total: u64,
    force: bool,
) {
    match reporter.lock() {
        Ok(mut reporter) => reporter.report(status, transferred, total, force),
        Err(error) => tracing::error!(%error, "Transfer progress lock is poisoned"),
    }
}

struct TransferProgressReporter {
    app: AppHandle,
    transfer_id: String,
    file_name: String,
    direction: String,
    last_event_at: Instant,
    last_bytes: u64,
    total_bytes: u64,
    bytes_per_second: f64,
}

impl TransferProgressReporter {
    fn new(app: AppHandle, transfer_id: String, file_name: String, direction: String) -> Self {
        Self {
            app,
            transfer_id,
            file_name,
            direction,
            last_event_at: Instant::now(),
            last_bytes: 0,
            total_bytes: 0,
            bytes_per_second: 0.0,
        }
    }

    fn report(&mut self, status: &str, transferred: u64, total: u64, force: bool) {
        let now = Instant::now();
        let elapsed = now.duration_since(self.last_event_at);
        let is_complete = total > 0 && transferred >= total;
        if !force && elapsed < PROGRESS_EVENT_INTERVAL && !is_complete {
            return;
        }
        if elapsed.as_secs_f64() > 0.0 {
            self.bytes_per_second =
                transferred.saturating_sub(self.last_bytes) as f64 / elapsed.as_secs_f64();
        }
        self.last_event_at = now;
        self.last_bytes = transferred;
        self.total_bytes = total;
        let percentage = if total == 0 {
            if status == "completed" { 100.0 } else { 0.0 }
        } else {
            (transferred as f64 / total as f64 * 100.0).clamp(0.0, 100.0)
        };
        if let Err(error) = emit_transfer_progress(
            &self.app,
            &self.transfer_id,
            &self.file_name,
            &self.direction,
            status,
            transferred,
            total,
            self.bytes_per_second,
            percentage,
        ) {
            tracing::error!(%error, "Failed to emit file transfer progress");
        }
    }

    fn finish(&mut self, status: &str) {
        let transferred = if status == "completed" {
            self.total_bytes
        } else {
            self.last_bytes
        };
        self.report(status, transferred, self.total_bytes, true);
    }
}

fn emit_transfer_progress(
    app: &AppHandle,
    transfer_id: &str,
    file_name: &str,
    direction: &str,
    status: &str,
    bytes_transferred: u64,
    total_bytes: u64,
    bytes_per_second: f64,
    percentage: f64,
) -> Result<(), String> {
    app.emit(
        TRANSFER_PROGRESS_EVENT,
        TransferProgress {
            transfer_id: transfer_id.to_string(),
            file_name: file_name.to_string(),
            direction: direction.to_string(),
            status: status.to_string(),
            percentage,
            bytes_transferred,
            total_bytes,
            bytes_per_second,
        },
    )
    .map_err(|error| format!("could not emit transfer progress event: {error}"))
}

pub fn start_pairing_listener(
    app: AppHandle,
    identity: Arc<DeviceIdentity>,
    device_name: String,
    sessions: PairingSessions,
    pairing_port: u16,
    transfer_tls_acceptor: TlsAcceptor,
    receive_settings: Arc<RwLock<ReceiveSettings>>,
    incoming_transfers: IncomingTransfers,
    trusted_public_key_lookup: TrustedPublicKeyLookup,
) -> Result<(), std::io::Error> {
    let address = SocketAddr::from(([0, 0, 0, 0], pairing_port));
    let listener = tauri::async_runtime::block_on(TcpListener::bind(address))?;

    tauri::async_runtime::spawn(async move {
        loop {
            match listener.accept().await {
                Ok((stream, peer_address)) => {
                    let app = app.clone();
                    let identity = identity.clone();
                    let device_name = device_name.clone();
                    let sessions = sessions.clone();
                    let transfer_tls_acceptor = transfer_tls_acceptor.clone();
                    let receive_settings = receive_settings.clone();
                    let incoming_transfers = incoming_transfers.clone();
                    let trusted_public_key_lookup = trusted_public_key_lookup.clone();
                    tauri::async_runtime::spawn(async move {
                        let result = receive_connection(
                            stream,
                            app,
                            identity,
                            device_name,
                            sessions,
                            transfer_tls_acceptor,
                            receive_settings,
                            incoming_transfers,
                            trusted_public_key_lookup,
                            peer_address,
                        )
                        .await;
                        if let Err(error) = result {
                            tracing::warn!(%error, "Rejected incoming connection");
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

async fn receive_connection(
    stream: TcpStream,
    app: AppHandle,
    identity: Arc<DeviceIdentity>,
    device_name: String,
    sessions: PairingSessions,
    transfer_tls_acceptor: TlsAcceptor,
    receive_settings: Arc<RwLock<ReceiveSettings>>,
    incoming_transfers: IncomingTransfers,
    trusted_public_key_lookup: TrustedPublicKeyLookup,
    peer_address: SocketAddr,
) -> Result<(), String> {
    let mut first_byte = [0; 1];
    timeout(TLS_HANDSHAKE_TIMEOUT, stream.peek(&mut first_byte))
        .await
        .map_err(|_| "incoming connection timed out before sending data".to_string())?
        .map_err(|error| format!("could not inspect incoming connection: {error}"))?;

    if first_byte[0] == 0x16 {
        let mut tls_stream = timeout(TLS_HANDSHAKE_TIMEOUT, transfer_tls_acceptor.accept(stream))
            .await
            .map_err(|_| "transfer TLS handshake timed out".to_string())?
            .map_err(|error| format!("transfer TLS handshake failed: {error}"))?;
        let progress = Arc::new(Mutex::new(None::<TransferProgressReporter>));
        let offer_progress = progress.clone();
        let offer_app = app.clone();
        let offer_transfers = incoming_transfers.clone();
        let offer_settings = receive_settings.clone();
        let offer_trusted_public_key_lookup = trusted_public_key_lookup.clone();
        let on_offer = move |offer: crate::transfer::TransferOffer| {
            let progress = offer_progress.clone();
            let app = offer_app.clone();
            let transfers = offer_transfers.clone();
            let settings = offer_settings.clone();
            let trusted_public_key_lookup = offer_trusted_public_key_lookup.clone();
            async move {
                let mut offer = offer;
                let (receiving_enabled, auto_accept_trusted) = {
                    let settings = settings
                        .read()
                        .map_err(|_| "receive settings lock is poisoned".to_string())?;
                    (settings.receiving_enabled, settings.auto_accept_trusted)
                };
                if !receiving_enabled {
                    return Ok(false);
                }

                let trusted = if let Some(sender) = &offer.sender {
                    if let Some(trusted_sender) = trusted_public_key_lookup(&sender.device_id)? {
                        security::verify_transfer_manifest_signature(
                            sender,
                            &trusted_sender.public_key,
                            &offer.transfer_id,
                            &offer.filename,
                            offer.total_bytes,
                            &offer.sha256,
                        )
                        .map_err(|error| {
                            format!("incoming transfer identity verification failed: {error}")
                        })?;
                        offer.sender_device_name = Some(trusted_sender.device_name);
                        offer.sender_trusted = true;
                        true
                    } else {
                        false
                    }
                } else {
                    false
                };

                let mut reporter = TransferProgressReporter::new(
                    app.clone(),
                    offer.transfer_id.clone(),
                    offer.filename.clone(),
                    "incoming".to_string(),
                );
                if trusted && auto_accept_trusted {
                    reporter.report("transferring", 0, offer.total_bytes, true);
                    *progress
                        .lock()
                        .map_err(|_| "transfer progress lock is poisoned".to_string())? =
                        Some(reporter);
                    return Ok(true);
                }

                let decision = transfers.register(offer.clone())?;
                app.emit(INCOMING_TRANSFER_EVENT, &offer).map_err(|error| {
                    let _ = transfers.remove(&offer.transfer_id);
                    format!("could not notify the user about incoming transfer: {error}")
                })?;
                reporter.report("waiting_for_acceptance", 0, offer.total_bytes, true);
                *progress
                    .lock()
                    .map_err(|_| "transfer progress lock is poisoned".to_string())? =
                    Some(reporter);

                match timeout(TRANSFER_ACCEPTANCE_TIMEOUT, decision).await {
                    Ok(Ok(true)) => Ok(true),
                    Ok(Ok(false)) => {
                        if let Ok(mut reporter) = progress.lock() {
                            if let Some(reporter) = reporter.as_mut() {
                                reporter.report("rejected", 0, offer.total_bytes, true);
                            }
                        }
                        Ok(false)
                    }
                    Ok(Err(_)) => {
                        transfers.remove(&offer.transfer_id)?;
                        Err("incoming transfer decision channel closed".to_string())
                    }
                    Err(_) => {
                        transfers.remove(&offer.transfer_id)?;
                        if let Ok(mut reporter) = progress.lock() {
                            if let Some(reporter) = reporter.as_mut() {
                                reporter.report("rejected", 0, offer.total_bytes, true);
                            }
                        }
                        Ok(false)
                    }
                }
            }
        };
        let transfer_progress = progress.clone();
        let on_progress = move |transferred, total| match transfer_progress.lock() {
            Ok(mut reporter) => {
                if let Some(reporter) = reporter.as_mut() {
                    reporter.report("transferring", transferred, total, false);
                }
            }
            Err(error) => tracing::error!(%error, "Transfer progress lock is poisoned"),
        };
        let destination_settings = receive_settings.clone();
        let received = crate::transfer::receive_file(
            &mut tls_stream,
            move || {
                destination_settings
                    .read()
                    .map(|settings| settings.destination_dir.clone())
                    .map_err(|_| "receive settings lock is poisoned".to_string())
            },
            peer_address.ip().to_string(),
            on_offer,
            on_progress,
        )
        .await;
        if let Ok(mut reporter) = progress.lock() {
            if let Some(reporter) = reporter.as_mut() {
                match &received {
                    Ok(_) => reporter.finish("completed"),
                    Err(error) if error == "transfer was rejected or expired" => {
                        reporter.finish("rejected")
                    }
                    Err(_) => reporter.finish("failed"),
                }
            }
        }
        received?;
        return Ok(());
    }

    receive_pairing_request(stream, app, identity, device_name, sessions).await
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

fn decode_fingerprint(fingerprint: &str) -> Result<[u8; 32], String> {
    if fingerprint.len() != 64 || !fingerprint.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("transfer TLS fingerprint must be 64 hexadecimal characters".to_string());
    }
    let mut decoded = [0; 32];
    for (index, byte) in decoded.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&fingerprint[index * 2..index * 2 + 2], 16)
            .map_err(|error| format!("invalid transfer TLS fingerprint: {error}"))?;
    }
    Ok(decoded)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn incoming_transfer_decision_is_available_to_the_command_layer() {
        let sessions = IncomingTransfers::default();
        let offer = crate::transfer::TransferOffer {
            transfer_id: uuid::Uuid::new_v4().to_string(),
            filename: "example.txt".to_string(),
            total_bytes: 10,
            sender_ip: "127.0.0.1".to_string(),
            sender_device_name: Some("Trusted sender".to_string()),
            sender_trusted: true,
            sha256: "0".repeat(64),
            sender: Some(
                crate::security::test_identity()
                    .sign_transfer_manifest("transfer-1", "example.txt", 10, &"0".repeat(64))
                    .unwrap(),
            ),
        };
        let receiver = sessions.register(offer.clone()).unwrap();

        assert_eq!(sessions.list().unwrap(), vec![offer.clone()]);
        sessions.resolve(&offer.transfer_id, true).unwrap();
        assert!(receiver.await.unwrap());
        assert!(sessions.list().unwrap().is_empty());
    }

    #[tokio::test]
    async fn transfers_a_file_over_pinned_tls() {
        let directory =
            std::env::temp_dir().join(format!("dropzone-networking-{}", uuid::Uuid::new_v4()));
        let received_dir = directory.join("received");
        tokio::fs::create_dir_all(&received_dir).await.unwrap();
        let source = directory.join("source.bin");
        let contents = vec![0xA5; 128 * 1024];
        tokio::fs::write(&source, &contents).await.unwrap();

        let (tls_acceptor, fingerprint) = create_transfer_tls_acceptor().unwrap();
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let address = listener.local_addr().unwrap();
        let receive_task = tokio::spawn(async move {
            let (socket, _) = listener.accept().await.unwrap();
            let mut tls_stream = tls_acceptor.accept(socket).await.unwrap();
            crate::transfer::receive_file(
                &mut tls_stream,
                || Ok(received_dir.clone()),
                "127.0.0.1".to_string(),
                |_| async { Ok(true) },
                |_, _| {},
            )
            .await
            .unwrap()
        });

        let tcp_stream = TcpStream::connect(address).await.unwrap();
        let server_name = ServerName::try_from(TLS_SERVER_NAME.to_string()).unwrap();
        let provider = tls_crypto_provider();
        let tls_config = ClientConfig::builder_with_provider(provider.clone())
            .with_protocol_versions(&[&rustls::version::TLS13, &rustls::version::TLS12])
            .unwrap()
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(PinnedCertificateVerifier {
                fingerprint: decode_fingerprint(&fingerprint).unwrap(),
                provider,
            }))
            .with_no_client_auth();
        let mut tls_stream = TlsConnector::from(Arc::new(tls_config))
            .connect(server_name, tcp_stream)
            .await
            .unwrap();
        crate::transfer::send_file(
            &mut tls_stream,
            &source,
            &uuid::Uuid::new_v4().to_string(),
            &crate::security::test_identity(),
            |_, _| {},
            || {},
        )
        .await
        .unwrap();
        let received_path = receive_task.await.unwrap();

        assert_eq!(tokio::fs::read(received_path).await.unwrap(), contents);
        tokio::fs::remove_dir_all(directory).await.unwrap();
    }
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
