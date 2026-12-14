use std::{
    future::Future,
    path::{Component, Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::{
    fs::{self, File, OpenOptions},
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
};
use uuid::Uuid;

use crate::security::{DeviceIdentity, TransferIdentityProof};

const CHUNK_SIZE: usize = 64 * 1024;
const CONTROL_FRAME_LIMIT: usize = 16 * 1024;

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TransferManifest {
    transfer_id: String,
    filename: String,
    size: u64,
    sha256: String,
    #[serde(default)]
    sender: Option<TransferIdentityProof>,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TransferOffer {
    pub transfer_id: String,
    pub filename: String,
    pub total_bytes: u64,
    pub sender_ip: String,
    pub sender_device_name: Option<String>,
    pub sender_trusted: bool,
    #[serde(skip_serializing)]
    pub sha256: String,
    #[serde(skip_serializing)]
    pub sender: Option<TransferIdentityProof>,
}

#[derive(Serialize, Deserialize)]
struct TransferDecision {
    accepted: bool,
}

#[derive(Serialize, Deserialize)]
struct TransferAck {
    success: bool,
    error: Option<String>,
}

pub async fn send_file<S, P, W>(
    stream: &mut S,
    source: &Path,
    transfer_id: &str,
    identity: &DeviceIdentity,
    mut on_progress: P,
    on_waiting: W,
) -> Result<(), String>
where
    S: AsyncRead + AsyncWrite + Unpin,
    P: FnMut(u64, u64),
    W: FnOnce(),
{
    let filename = source
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| "source file name is not valid UTF-8".to_string())?
        .to_string();
    validate_filename(&filename)?;

    let metadata = fs::metadata(source)
        .await
        .map_err(|error| format!("could not read source file metadata: {error}"))?;
    if !metadata.is_file() {
        return Err("source path is not a regular file".to_string());
    }

    let size = metadata.len();
    let sha256 = hash_file(source).await?;
    let sender = identity
        .sign_transfer_manifest(transfer_id, &filename, size, &sha256)
        .map_err(|error| format!("could not authenticate transfer sender: {error}"))?;
    let manifest = TransferManifest {
        transfer_id: transfer_id.to_string(),
        filename,
        size,
        sha256,
        sender: Some(sender),
    };
    write_frame(stream, &manifest).await?;
    on_waiting();

    let decision: TransferDecision = read_frame(stream).await?;
    if !decision.accepted {
        return Err("transfer was rejected by the receiver".to_string());
    }

    let mut file = File::open(source)
        .await
        .map_err(|error| format!("could not open source file: {error}"))?;
    let mut buffer = vec![0; CHUNK_SIZE];
    let mut remaining = size;
    while remaining > 0 {
        let chunk_length = remaining.min(CHUNK_SIZE as u64) as usize;
        file.read_exact(&mut buffer[..chunk_length])
            .await
            .map_err(|error| format!("source file changed during transfer: {error}"))?;
        stream
            .write_all(&buffer[..chunk_length])
            .await
            .map_err(|error| format!("could not send file chunk: {error}"))?;
        remaining -= chunk_length as u64;
        on_progress(size - remaining, size);
    }

    let ack: TransferAck = read_frame(stream).await?;
    if ack.success {
        Ok(())
    } else {
        Err(ack
            .error
            .unwrap_or_else(|| "receiver rejected the file".to_string()))
    }
}

pub async fn receive_file<S, D, F, Fut, P>(
    stream: &mut S,
    destination: D,
    sender_ip: String,
    on_offer: F,
    on_progress: P,
) -> Result<PathBuf, String>
where
    S: AsyncRead + AsyncWrite + Unpin,
    D: FnOnce() -> Result<PathBuf, String>,
    F: FnOnce(TransferOffer) -> Fut,
    Fut: Future<Output = Result<bool, String>>,
    P: FnMut(u64, u64),
{
    let manifest: TransferManifest = match read_frame(stream).await {
        Ok(manifest) => manifest,
        Err(error) => {
            let _ = write_ack(stream, false, Some(error.clone())).await;
            return Err(error);
        }
    };

    if uuid::Uuid::parse_str(&manifest.transfer_id).is_err() {
        let error = "transfer ID in metadata is invalid".to_string();
        let _ = write_frame(stream, &TransferDecision { accepted: false }).await;
        return Err(error);
    }
    if let Err(error) = validate_filename(&manifest.filename) {
        let _ = write_frame(stream, &TransferDecision { accepted: false }).await;
        return Err(error);
    }
    let offer = TransferOffer {
        transfer_id: manifest.transfer_id.clone(),
        filename: manifest.filename.clone(),
        total_bytes: manifest.size,
        sender_ip,
        sender_device_name: None,
        sender_trusted: false,
        sha256: manifest.sha256.clone(),
        sender: manifest.sender.clone(),
    };
    let accepted = match on_offer(offer).await {
        Ok(accepted) => accepted,
        Err(error) => {
            let _ = write_frame(stream, &TransferDecision { accepted: false }).await;
            return Err(error);
        }
    };
    write_frame(stream, &TransferDecision { accepted }).await?;
    if !accepted {
        return Err("transfer was rejected or expired".to_string());
    }

    let destination = match destination() {
        Ok(destination) => destination,
        Err(error) => {
            let _ = write_ack(stream, false, Some(error.clone())).await;
            return Err(error);
        }
    };
    let received_path = receive_file_contents(stream, &destination, manifest, on_progress).await;
    match received_path {
        Ok(path) => {
            write_ack(stream, true, None).await?;
            Ok(path)
        }
        Err(error) => {
            write_ack(stream, false, Some(error.clone())).await?;
            Err(error)
        }
    }
}

async fn receive_file_contents<S, P>(
    stream: &mut S,
    destination: &Path,
    manifest: TransferManifest,
    mut on_progress: P,
) -> Result<PathBuf, String>
where
    S: AsyncRead + AsyncWrite + Unpin,
    P: FnMut(u64, u64),
{
    validate_filename(&manifest.filename)?;
    if manifest.sha256.len() != 64 || !manifest.sha256.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        return Err("file checksum in transfer manifest is invalid".to_string());
    }

    let destination = fs::canonicalize(destination)
        .await
        .map_err(|error| format!("could not resolve destination directory: {error}"))?;
    if !fs::metadata(&destination)
        .await
        .map_err(|error| format!("could not inspect destination directory: {error}"))?
        .is_dir()
    {
        return Err("destination is not a directory".to_string());
    }

    let output_path = destination.join(&manifest.filename);
    let temporary_path = destination.join(format!(".dropzone-{}.part", Uuid::new_v4()));
    let mut output = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary_path)
        .await
        .map_err(|error| format!("could not create temporary destination file: {error}"))?;

    let write_result = async {
        let mut hasher = Sha256::new();
        let mut buffer = vec![0; CHUNK_SIZE];
        let mut remaining = manifest.size;
        on_progress(0, manifest.size);
        while remaining > 0 {
            let chunk_length = remaining.min(CHUNK_SIZE as u64) as usize;
            stream
                .read_exact(&mut buffer[..chunk_length])
                .await
                .map_err(|error| format!("could not receive file chunk: {error}"))?;
            output
                .write_all(&buffer[..chunk_length])
                .await
                .map_err(|error| format!("could not write received file chunk: {error}"))?;
            hasher.update(&buffer[..chunk_length]);
            remaining -= chunk_length as u64;
            on_progress(manifest.size - remaining, manifest.size);
        }
        output
            .sync_all()
            .await
            .map_err(|error| format!("could not flush received file: {error}"))?;

        let actual_sha256 = format!("{:x}", hasher.finalize());
        if !actual_sha256.eq_ignore_ascii_case(&manifest.sha256) {
            return Err("received file failed SHA-256 integrity verification".to_string());
        }
        Ok(())
    }
    .await;
    drop(output);

    if let Err(error) = write_result {
        remove_temporary_file(&temporary_path).await;
        return Err(error);
    }

    if let Err(error) = fs::hard_link(&temporary_path, &output_path).await {
        remove_temporary_file(&temporary_path).await;
        return Err(format!(
            "could not publish received file without overwriting: {error}"
        ));
    }
    fs::remove_file(&temporary_path)
        .await
        .map_err(|error| format!("could not clean up temporary received file: {error}"))?;

    Ok(output_path)
}

async fn remove_temporary_file(path: &Path) {
    if let Err(error) = fs::remove_file(path).await {
        if error.kind() != std::io::ErrorKind::NotFound {
            tracing::warn!(%error, "Could not remove incomplete received file");
        }
    }
}

fn validate_filename(filename: &str) -> Result<(), String> {
    let mut components = Path::new(filename).components();
    if filename.is_empty()
        || filename.contains(['/', '\\', ':'])
        || filename.chars().any(char::is_control)
        || !matches!(components.next(), Some(Component::Normal(component)) if component == filename)
        || components.next().is_some()
    {
        return Err("file name is not a safe single path component".to_string());
    }
    Ok(())
}

async fn hash_file(path: &Path) -> Result<String, String> {
    let mut file = File::open(path)
        .await
        .map_err(|error| format!("could not open source file for hashing: {error}"))?;
    let mut buffer = vec![0; CHUNK_SIZE];
    let mut hasher = Sha256::new();
    loop {
        let bytes_read = file
            .read(&mut buffer)
            .await
            .map_err(|error| format!("could not calculate source file checksum: {error}"))?;
        if bytes_read == 0 {
            break;
        }
        hasher.update(&buffer[..bytes_read]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

async fn write_frame<S, T>(stream: &mut S, value: &T) -> Result<(), String>
where
    S: AsyncWrite + Unpin,
    T: Serialize,
{
    let payload = serde_json::to_vec(value)
        .map_err(|error| format!("could not encode transfer metadata: {error}"))?;
    if payload.is_empty() || payload.len() > CONTROL_FRAME_LIMIT {
        return Err("transfer metadata exceeds the protocol size limit".to_string());
    }
    let length = u32::try_from(payload.len())
        .map_err(|_| "transfer metadata length is invalid".to_string())?;
    stream
        .write_u32(length)
        .await
        .map_err(|error| format!("could not send transfer metadata length: {error}"))?;
    stream
        .write_all(&payload)
        .await
        .map_err(|error| format!("could not send transfer metadata: {error}"))
}

async fn read_frame<S, T>(stream: &mut S) -> Result<T, String>
where
    S: AsyncRead + Unpin,
    T: for<'de> Deserialize<'de>,
{
    let length = stream
        .read_u32()
        .await
        .map_err(|error| format!("could not read transfer metadata length: {error}"))?
        as usize;
    if length == 0 || length > CONTROL_FRAME_LIMIT {
        return Err("transfer metadata length is outside the protocol limit".to_string());
    }

    let mut payload = vec![0; length];
    stream
        .read_exact(&mut payload)
        .await
        .map_err(|error| format!("could not read transfer metadata: {error}"))?;
    serde_json::from_slice(&payload)
        .map_err(|error| format!("transfer metadata does not match the protocol: {error}"))
}

async fn write_ack<S>(stream: &mut S, success: bool, error: Option<String>) -> Result<(), String>
where
    S: AsyncWrite + Unpin,
{
    write_frame(stream, &TransferAck { success, error }).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::duplex;

    #[test]
    fn transfer_manifest_without_sender_proof_remains_supported() {
        let manifest: TransferManifest = serde_json::from_str(
            r#"{"transferId":"legacy","filename":"file.txt","size":0,"sha256":""}"#,
        )
        .unwrap();

        assert!(manifest.sender.is_none());
    }

    #[test]
    fn rejects_path_traversal_and_platform_separators() {
        for filename in [
            "../outside.txt",
            "folder/file.txt",
            r"..\outside.txt",
            "C:outside.txt",
        ] {
            assert!(validate_filename(filename).is_err(), "{filename}");
        }
        assert!(validate_filename("safe-file.txt").is_ok());
    }

    #[tokio::test]
    async fn transfers_chunks_and_verifies_the_received_file() {
        let directory = std::env::temp_dir().join(format!("dropzone-transfer-{}", Uuid::new_v4()));
        fs::create_dir_all(&directory).await.unwrap();
        let source = directory.join("source.bin");
        let destination = directory.join("received");
        fs::create_dir(&destination).await.unwrap();
        let contents = vec![0x5a; CHUNK_SIZE + 17];
        fs::write(&source, &contents).await.unwrap();

        let (mut sender, mut receiver) = duplex(CHUNK_SIZE * 2);
        let send_task = tokio::spawn(async move {
            send_file(
                &mut sender,
                &source,
                &Uuid::new_v4().to_string(),
                &crate::security::test_identity(),
                |_, _| {},
                || {},
            )
            .await
        });
        let received_path = receive_file(
            &mut receiver,
            || Ok(destination.clone()),
            "127.0.0.1".to_string(),
            |_| async { Ok(true) },
            |_, _| {},
        )
        .await
        .unwrap();
        send_task.await.unwrap().unwrap();

        assert_eq!(fs::read(&received_path).await.unwrap(), contents);
        fs::remove_dir_all(directory).await.unwrap();
    }

    #[tokio::test]
    async fn rejects_a_received_file_with_a_mismatched_hash() {
        let directory = std::env::temp_dir().join(format!("dropzone-transfer-{}", Uuid::new_v4()));
        fs::create_dir_all(&directory).await.unwrap();
        let (mut sender, mut receiver) = duplex(1024);
        let receive_directory = directory.clone();
        let receive_task = tokio::spawn(async move {
            receive_file(
                &mut receiver,
                || Ok(receive_directory.clone()),
                "127.0.0.1".to_string(),
                |_| async { Ok(true) },
                |_, _| {},
            )
            .await
        });

        write_frame(
            &mut sender,
            &TransferManifest {
                transfer_id: Uuid::new_v4().to_string(),
                filename: "file.bin".to_string(),
                size: 3,
                sha256: "0".repeat(64),
                sender: Some(
                    crate::security::test_identity()
                        .sign_transfer_manifest(
                            &Uuid::new_v4().to_string(),
                            "file.bin",
                            3,
                            &"0".repeat(64),
                        )
                        .unwrap(),
                ),
            },
        )
        .await
        .unwrap();
        let decision: TransferDecision = read_frame(&mut sender).await.unwrap();
        assert!(decision.accepted);
        sender.write_all(b"abc").await.unwrap();
        let ack: TransferAck = read_frame(&mut sender).await.unwrap();

        assert!(!ack.success);
        assert!(receive_task.await.unwrap().is_err());
        fs::remove_dir_all(directory).await.unwrap();
    }

    #[tokio::test]
    async fn refusal_prevents_file_bytes_from_being_sent() {
        let directory = std::env::temp_dir().join(format!("dropzone-transfer-{}", Uuid::new_v4()));
        fs::create_dir_all(&directory).await.unwrap();
        let source = directory.join("source.bin");
        let destination = directory.join("received");
        fs::create_dir(&destination).await.unwrap();
        fs::write(&source, b"private file contents").await.unwrap();

        let (mut sender, mut receiver) = duplex(1024);
        let receive_directory = destination.clone();
        let receive_task = tokio::spawn(async move {
            receive_file(
                &mut receiver,
                || Ok(receive_directory.clone()),
                "127.0.0.1".to_string(),
                |_| async { Ok(false) },
                |_, _| {},
            )
            .await
        });
        let result = send_file(
            &mut sender,
            &source,
            &Uuid::new_v4().to_string(),
            &crate::security::test_identity(),
            |_, _| {},
            || {},
        )
        .await;

        assert_eq!(result.unwrap_err(), "transfer was rejected by the receiver");
        assert!(receive_task.await.unwrap().is_err());
        assert!(
            !fs::try_exists(destination.join("source.bin"))
                .await
                .unwrap()
        );
        fs::remove_dir_all(directory).await.unwrap();
    }
}
