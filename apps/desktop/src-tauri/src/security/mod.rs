use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use hkdf::Hkdf;
use rand::rngs::OsRng;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use x25519_dalek::{PublicKey as X25519PublicKey, StaticSecret};
use zeroize::Zeroize;

const KEYRING_SERVICE: &str = "com.albocoq.dropzone";
const KEYRING_USER: &str = "device-signing-key";
const PAIRING_PROTOCOL_VERSION: u8 = 1;
const PAIRING_CODE_LIFETIME: Duration = Duration::from_secs(5 * 60);
const PAIRING_CODE_SPACE: u64 = 1_000_000;

#[derive(Debug, thiserror::Error)]
pub enum SecurityError {
    #[error("platform secure storage error: {0}")]
    KeyStore(String),
    #[error("invalid device identity or pairing message")]
    InvalidMessage,
    #[error("cryptographic operation failed")]
    CryptographicFailure,
}

pub struct DeviceIdentity {
    signing_key: SigningKey,
    pub device_id: String,
    pub public_key: String,
    pub fingerprint: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TransferIdentityProof {
    pub device_id: String,
    pub public_key: String,
    pub signature: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceIdentityView {
    pub device_id: String,
    pub device_name: String,
    pub public_key: String,
    pub fingerprint: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairingRequest {
    pub version: u8,
    pub device_id: String,
    pub device_name: String,
    pub public_key: String,
    pub ephemeral_public_key: String,
    pub nonce: String,
    pub signature: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairingResponse {
    pub version: u8,
    pub device_id: String,
    pub device_name: String,
    pub public_key: String,
    pub ephemeral_public_key: String,
    pub nonce: String,
    pub signature: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PeerIdentity {
    pub device_id: String,
    pub device_name: String,
    pub public_key: String,
    pub fingerprint: String,
}

pub struct InitiatorHandshake {
    request: PairingRequest,
    ephemeral_secret: StaticSecret,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingPairingView {
    pub device_id: String,
    pub device_name: String,
    pub fingerprint: String,
    pub verification_code: String,
    pub expires_at: u64,
}

pub struct PendingPairing {
    peer: PeerIdentity,
    verification_code: String,
    expires_at: u64,
}

#[derive(Clone, Default)]
pub struct PairingSessions {
    pending: Arc<Mutex<HashMap<String, PendingPairing>>>,
}

impl DeviceIdentity {
    fn from_signing_key(signing_key: SigningKey) -> Self {
        let public_key = encode_hex(signing_key.verifying_key().as_bytes());
        let device_id = hex_digest(signing_key.verifying_key().as_bytes());
        let fingerprint = format_fingerprint(signing_key.verifying_key().as_bytes());
        Self {
            signing_key,
            device_id,
            public_key,
            fingerprint,
        }
    }

    pub fn view(&self) -> DeviceIdentityView {
        DeviceIdentityView {
            device_id: self.device_id.clone(),
            device_name: local_device_name(),
            public_key: self.public_key.clone(),
            fingerprint: self.fingerprint.clone(),
        }
    }

    pub fn sign_transfer_manifest(
        &self,
        transfer_id: &str,
        filename: &str,
        size: u64,
        sha256: &str,
    ) -> Result<TransferIdentityProof, SecurityError> {
        let signature = self.signing_key.sign(&transfer_manifest_signing_bytes(
            &self.device_id,
            transfer_id,
            filename,
            size,
            sha256,
        ));
        Ok(TransferIdentityProof {
            device_id: self.device_id.clone(),
            public_key: self.public_key.clone(),
            signature: encode_hex(&signature.to_bytes()),
        })
    }
}

pub fn verify_transfer_manifest_signature(
    proof: &TransferIdentityProof,
    trusted_public_key: &str,
    transfer_id: &str,
    filename: &str,
    size: u64,
    sha256: &str,
) -> Result<(), SecurityError> {
    if proof.public_key != trusted_public_key {
        return Err(SecurityError::InvalidMessage);
    }
    let public_key = decode_array::<32>(&proof.public_key)?;
    if hex_digest(&public_key) != proof.device_id {
        return Err(SecurityError::InvalidMessage);
    }
    let signature = Signature::from_bytes(&decode_array::<64>(&proof.signature)?);
    VerifyingKey::from_bytes(&public_key)
        .map_err(|_| SecurityError::InvalidMessage)?
        .verify(
            &transfer_manifest_signing_bytes(&proof.device_id, transfer_id, filename, size, sha256),
            &signature,
        )
        .map_err(|_| SecurityError::InvalidMessage)
}

#[cfg(test)]
pub(crate) fn test_identity() -> DeviceIdentity {
    DeviceIdentity::from_signing_key(SigningKey::generate(&mut OsRng))
}

pub fn load_or_create_identity(profile: Option<&str>) -> Result<DeviceIdentity, SecurityError> {
    let service = profile
        .map(|profile| format!("{KEYRING_SERVICE}.{profile}"))
        .unwrap_or_else(|| KEYRING_SERVICE.to_string());
    let entry = keyring::Entry::new(&service, KEYRING_USER)
        .map_err(|error| SecurityError::KeyStore(error.to_string()))?;

    let mut secret = match entry.get_secret() {
        Ok(secret) => secret,
        Err(keyring::Error::NoEntry) => {
            let signing_key = SigningKey::generate(&mut OsRng);
            let mut secret = signing_key.to_bytes();
            if let Err(error) = entry.set_secret(&secret) {
                secret.zeroize();
                return Err(SecurityError::KeyStore(error.to_string()));
            }
            let persisted_secret = secret.to_vec();
            secret.zeroize();
            persisted_secret
        }
        Err(error) => return Err(SecurityError::KeyStore(error.to_string())),
    };

    let key_bytes: [u8; 32] = match <&[u8; 32]>::try_from(secret.as_slice()) {
        Ok(key_bytes) => *key_bytes,
        Err(_) => {
            secret.zeroize();
            return Err(SecurityError::InvalidMessage);
        }
    };
    secret.zeroize();
    let signing_key = SigningKey::from_bytes(&key_bytes);
    let mut key_bytes = key_bytes;
    key_bytes.zeroize();
    Ok(DeviceIdentity::from_signing_key(signing_key))
}

pub fn local_device_name() -> String {
    ["COMPUTERNAME", "HOSTNAME", "USER"]
        .iter()
        .filter_map(|key| std::env::var(key).ok())
        .find(|value| !value.trim().is_empty())
        .unwrap_or_else(|| "DROPZONE".to_string())
}

pub fn create_initiator_handshake(
    identity: &DeviceIdentity,
    device_name: &str,
) -> Result<InitiatorHandshake, SecurityError> {
    let device_name = validate_device_name(device_name)?;
    let ephemeral_secret = StaticSecret::random_from_rng(OsRng);
    let ephemeral_public_key = X25519PublicKey::from(&ephemeral_secret);
    let mut nonce = [0u8; 32];
    rand::RngCore::fill_bytes(&mut OsRng, &mut nonce);

    let mut request = PairingRequest {
        version: PAIRING_PROTOCOL_VERSION,
        device_id: identity.device_id.clone(),
        device_name,
        public_key: identity.public_key.clone(),
        ephemeral_public_key: encode_hex(ephemeral_public_key.as_bytes()),
        nonce: encode_hex(&nonce),
        signature: String::new(),
    };
    request.signature = encode_hex(
        &identity
            .signing_key
            .sign(&request_signing_bytes(&request)?)
            .to_bytes(),
    );

    Ok(InitiatorHandshake {
        request,
        ephemeral_secret,
    })
}

impl InitiatorHandshake {
    pub fn request(&self) -> &PairingRequest {
        &self.request
    }

    pub fn finish(
        self,
        response: &PairingResponse,
    ) -> Result<(PeerIdentity, String), SecurityError> {
        validate_response(&self.request, response)?;
        let peer_public_key = decode_array::<32>(&response.ephemeral_public_key)?;
        let peer_secret = X25519PublicKey::from(peer_public_key);
        let shared_secret = self.ephemeral_secret.diffie_hellman(&peer_secret);
        if shared_secret.as_bytes().iter().all(|byte| *byte == 0) {
            return Err(SecurityError::InvalidMessage);
        }

        let peer = peer_identity(
            &response.device_id,
            &response.device_name,
            &response.public_key,
        )?;
        let code = derive_verification_code(shared_secret.as_bytes(), &self.request, response)?;
        Ok((peer, code))
    }
}

pub fn accept_initiator_handshake(
    identity: &DeviceIdentity,
    device_name: &str,
    request: &PairingRequest,
) -> Result<(PairingResponse, PeerIdentity, String), SecurityError> {
    validate_request(request)?;
    if request.device_id == identity.device_id {
        return Err(SecurityError::InvalidMessage);
    }

    let device_name = validate_device_name(device_name)?;
    let ephemeral_secret = StaticSecret::random_from_rng(OsRng);
    let ephemeral_public_key = X25519PublicKey::from(&ephemeral_secret);
    let mut nonce = [0u8; 32];
    rand::RngCore::fill_bytes(&mut OsRng, &mut nonce);

    let mut response = PairingResponse {
        version: PAIRING_PROTOCOL_VERSION,
        device_id: identity.device_id.clone(),
        device_name,
        public_key: identity.public_key.clone(),
        ephemeral_public_key: encode_hex(ephemeral_public_key.as_bytes()),
        nonce: encode_hex(&nonce),
        signature: String::new(),
    };
    response.signature = encode_hex(
        &identity
            .signing_key
            .sign(&response_signing_bytes(request, &response)?)
            .to_bytes(),
    );

    let peer = peer_identity(
        &request.device_id,
        &request.device_name,
        &request.public_key,
    )?;
    let peer_ephemeral_key =
        X25519PublicKey::from(decode_array::<32>(&request.ephemeral_public_key)?);
    let shared_secret = ephemeral_secret.diffie_hellman(&peer_ephemeral_key);
    if shared_secret.as_bytes().iter().all(|byte| *byte == 0) {
        return Err(SecurityError::InvalidMessage);
    }

    let code = derive_verification_code(shared_secret.as_bytes(), request, &response)?;
    Ok((response, peer, code))
}

impl PairingSessions {
    pub fn insert(
        &self,
        peer: PeerIdentity,
        verification_code: String,
    ) -> Result<PendingPairingView, String> {
        let expires_at = SystemTime::now()
            .checked_add(PAIRING_CODE_LIFETIME)
            .and_then(|expiry| expiry.duration_since(UNIX_EPOCH).ok())
            .map(|expiry| expiry.as_secs())
            .ok_or_else(|| "could not calculate pairing expiry".to_string())?;
        let view = PendingPairingView {
            device_id: peer.device_id.clone(),
            device_name: peer.device_name.clone(),
            fingerprint: peer.fingerprint.clone(),
            verification_code: verification_code.clone(),
            expires_at,
        };
        let mut pending = self
            .pending
            .lock()
            .map_err(|_| "pairing session lock is poisoned".to_string())?;
        pending.retain(|_, session| session.expires_at > unix_timestamp());
        pending.insert(
            peer.device_id.clone(),
            PendingPairing {
                peer,
                verification_code,
                expires_at,
            },
        );
        Ok(view)
    }

    pub fn list(&self) -> Result<Vec<PendingPairingView>, String> {
        let now = unix_timestamp();
        let mut pending = self
            .pending
            .lock()
            .map_err(|_| "pairing session lock is poisoned".to_string())?;
        pending.retain(|_, session| session.expires_at > now);
        let mut sessions: Vec<_> = pending
            .values()
            .map(|session| PendingPairingView {
                device_id: session.peer.device_id.clone(),
                device_name: session.peer.device_name.clone(),
                fingerprint: session.peer.fingerprint.clone(),
                verification_code: session.verification_code.clone(),
                expires_at: session.expires_at,
            })
            .collect();
        sessions.sort_by(|left, right| left.device_id.cmp(&right.device_id));
        Ok(sessions)
    }

    pub fn get(&self, device_id: &str) -> Result<PendingPairing, String> {
        let mut pending = self
            .pending
            .lock()
            .map_err(|_| "pairing session lock is poisoned".to_string())?;
        pending.retain(|_, session| session.expires_at > unix_timestamp());
        pending
            .get(device_id)
            .map(|session| PendingPairing {
                peer: session.peer.clone(),
                verification_code: session.verification_code.clone(),
                expires_at: session.expires_at,
            })
            .ok_or_else(|| "pairing session was not found or has expired".to_string())
    }

    pub fn remove(&self, device_id: &str) -> Result<(), String> {
        self.pending
            .lock()
            .map_err(|_| "pairing session lock is poisoned".to_string())?
            .remove(device_id);
        Ok(())
    }
}

impl PendingPairing {
    pub fn peer(&self) -> &PeerIdentity {
        &self.peer
    }

    pub fn is_valid_code(&self, provided_code: &str) -> bool {
        if self.expires_at <= unix_timestamp()
            || provided_code.len() != 6
            || !provided_code.bytes().all(|byte| byte.is_ascii_digit())
        {
            return false;
        }

        self.verification_code
            .bytes()
            .zip(provided_code.bytes())
            .fold(0u8, |difference, (expected, actual)| {
                difference | (expected ^ actual)
            })
            == 0
    }
}

fn validate_request(request: &PairingRequest) -> Result<(), SecurityError> {
    if request.version != PAIRING_PROTOCOL_VERSION {
        return Err(SecurityError::InvalidMessage);
    }
    validate_device_name(&request.device_name)?;
    let public_key = decode_array::<32>(&request.public_key)?;
    let ephemeral = decode_array::<32>(&request.ephemeral_public_key)?;
    let nonce = decode_array::<32>(&request.nonce)?;
    let signature = Signature::from_bytes(&decode_array::<64>(&request.signature)?);
    if hex_digest(&public_key) != request.device_id {
        return Err(SecurityError::InvalidMessage);
    }
    let key = VerifyingKey::from_bytes(&public_key).map_err(|_| SecurityError::InvalidMessage)?;
    key.verify(&request_signing_bytes(request)?, &signature)
        .map_err(|_| SecurityError::InvalidMessage)?;
    if ephemeral.iter().all(|byte| *byte == 0) || nonce.iter().all(|byte| *byte == 0) {
        return Err(SecurityError::InvalidMessage);
    }
    Ok(())
}

fn validate_response(
    request: &PairingRequest,
    response: &PairingResponse,
) -> Result<(), SecurityError> {
    validate_request(request)?;
    if response.version != PAIRING_PROTOCOL_VERSION || response.device_id == request.device_id {
        return Err(SecurityError::InvalidMessage);
    }
    validate_device_name(&response.device_name)?;
    let public_key = decode_array::<32>(&response.public_key)?;
    let ephemeral = decode_array::<32>(&response.ephemeral_public_key)?;
    let nonce = decode_array::<32>(&response.nonce)?;
    let signature = Signature::from_bytes(&decode_array::<64>(&response.signature)?);
    if hex_digest(&public_key) != response.device_id
        || ephemeral.iter().all(|byte| *byte == 0)
        || nonce.iter().all(|byte| *byte == 0)
    {
        return Err(SecurityError::InvalidMessage);
    }
    VerifyingKey::from_bytes(&public_key)
        .map_err(|_| SecurityError::InvalidMessage)?
        .verify(&response_signing_bytes(request, response)?, &signature)
        .map_err(|_| SecurityError::InvalidMessage)
}

fn request_signing_bytes(request: &PairingRequest) -> Result<Vec<u8>, SecurityError> {
    let public_key = decode_array::<32>(&request.public_key)?;
    let ephemeral = decode_array::<32>(&request.ephemeral_public_key)?;
    let nonce = decode_array::<32>(&request.nonce)?;
    Ok(encoded_fields(&[
        b"DROPZONE-PAIRING-REQUEST-V1",
        request.device_id.as_bytes(),
        request.device_name.as_bytes(),
        &public_key,
        &ephemeral,
        &nonce,
    ]))
}

fn response_signing_bytes(
    request: &PairingRequest,
    response: &PairingResponse,
) -> Result<Vec<u8>, SecurityError> {
    let request_signature = decode_array::<64>(&request.signature)?;
    let public_key = decode_array::<32>(&response.public_key)?;
    let ephemeral = decode_array::<32>(&response.ephemeral_public_key)?;
    let nonce = decode_array::<32>(&response.nonce)?;
    Ok(encoded_fields(&[
        b"DROPZONE-PAIRING-RESPONSE-V1",
        request.device_id.as_bytes(),
        request.ephemeral_public_key.as_bytes(),
        request.nonce.as_bytes(),
        &request_signature,
        response.device_id.as_bytes(),
        response.device_name.as_bytes(),
        &public_key,
        &ephemeral,
        &nonce,
    ]))
}

fn transfer_manifest_signing_bytes(
    device_id: &str,
    transfer_id: &str,
    filename: &str,
    size: u64,
    sha256: &str,
) -> Vec<u8> {
    encoded_fields(&[
        b"DROPZONE-TRANSFER-MANIFEST-V1",
        device_id.as_bytes(),
        transfer_id.as_bytes(),
        filename.as_bytes(),
        &size.to_be_bytes(),
        sha256.as_bytes(),
    ])
}

fn derive_verification_code(
    shared_secret: &[u8; 32],
    request: &PairingRequest,
    response: &PairingResponse,
) -> Result<String, SecurityError> {
    let request_nonce = decode_array::<32>(&request.nonce)?;
    let response_nonce = decode_array::<32>(&response.nonce)?;
    let mut salt = [0u8; 64];
    salt[..32].copy_from_slice(&request_nonce);
    salt[32..].copy_from_slice(&response_nonce);
    let hkdf = Hkdf::<Sha256>::new(Some(&salt), shared_secret);
    let transcript = encoded_fields(&[
        b"DROPZONE-PAIRING-CODE-V1",
        request.device_id.as_bytes(),
        response.device_id.as_bytes(),
        request.ephemeral_public_key.as_bytes(),
        response.ephemeral_public_key.as_bytes(),
        request.nonce.as_bytes(),
        response.nonce.as_bytes(),
    ]);

    let range = u64::MAX - (u64::MAX % PAIRING_CODE_SPACE);
    for counter in 0u8..=u8::MAX {
        let mut info = transcript.clone();
        info.push(counter);
        let mut candidate = [0u8; 8];
        hkdf.expand(&info, &mut candidate)
            .map_err(|_| SecurityError::CryptographicFailure)?;
        let number = u64::from_be_bytes(candidate);
        if number < range {
            return Ok(format!("{:06}", number % PAIRING_CODE_SPACE));
        }
    }
    Err(SecurityError::CryptographicFailure)
}

fn peer_identity(
    device_id: &str,
    device_name: &str,
    public_key: &str,
) -> Result<PeerIdentity, SecurityError> {
    let public_key_bytes = decode_array::<32>(public_key)?;
    if hex_digest(&public_key_bytes) != device_id {
        return Err(SecurityError::InvalidMessage);
    }
    Ok(PeerIdentity {
        device_id: device_id.to_string(),
        device_name: validate_device_name(device_name)?,
        public_key: public_key.to_string(),
        fingerprint: format_fingerprint(&public_key_bytes),
    })
}

fn validate_device_name(device_name: &str) -> Result<String, SecurityError> {
    let name = device_name.trim();
    if name.is_empty() || name.len() > 128 || name.chars().any(char::is_control) {
        return Err(SecurityError::InvalidMessage);
    }
    Ok(name.to_string())
}

fn encoded_fields(fields: &[&[u8]]) -> Vec<u8> {
    let mut encoded = Vec::new();
    for field in fields {
        encoded.extend_from_slice(&(field.len() as u32).to_be_bytes());
        encoded.extend_from_slice(field);
    }
    encoded
}

fn decode_array<const N: usize>(encoded: &str) -> Result<[u8; N], SecurityError> {
    if encoded.len() != N * 2 {
        return Err(SecurityError::InvalidMessage);
    }
    let mut bytes = [0u8; N];
    for (index, pair) in encoded.as_bytes().chunks_exact(2).enumerate() {
        let high = hex_digit(pair[0]).ok_or(SecurityError::InvalidMessage)?;
        let low = hex_digit(pair[1]).ok_or(SecurityError::InvalidMessage)?;
        bytes[index] = (high << 4) | low;
    }
    Ok(bytes)
}

fn hex_digit(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn encode_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut encoded = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        encoded.push(HEX[(byte >> 4) as usize] as char);
        encoded.push(HEX[(byte & 0x0f) as usize] as char);
    }
    encoded
}

fn hex_digest(bytes: &[u8]) -> String {
    encode_hex(&Sha256::digest(bytes))
}

fn format_fingerprint(public_key: &[u8]) -> String {
    let digest = Sha256::digest(public_key);
    format!(
        "SHA-256:{}",
        digest
            .chunks_exact(2)
            .map(|pair| format!("{:02X}{:02X}", pair[0], pair[1]))
            .collect::<Vec<_>>()
            .join(":")
    )
}

fn unix_timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transfer_manifest_signature_binds_trusted_identity_and_file_metadata() {
        let identity = test_identity();
        let proof = identity
            .sign_transfer_manifest("transfer-1", "report.txt", 42, &"a".repeat(64))
            .expect("transfer manifest should be signed");

        assert!(
            verify_transfer_manifest_signature(
                &proof,
                &identity.public_key,
                "transfer-1",
                "report.txt",
                42,
                &"a".repeat(64),
            )
            .is_ok()
        );
        assert!(
            verify_transfer_manifest_signature(
                &proof,
                &identity.public_key,
                "transfer-1",
                "other.txt",
                42,
                &"a".repeat(64),
            )
            .is_err()
        );
        assert!(
            verify_transfer_manifest_signature(
                &proof,
                "0".repeat(64).as_str(),
                "transfer-1",
                "report.txt",
                42,
                &"a".repeat(64),
            )
            .is_err()
        );
    }

    #[test]
    fn signed_handshake_derives_matching_six_digit_codes() {
        let first = DeviceIdentity::from_signing_key(SigningKey::generate(&mut OsRng));
        let second = DeviceIdentity::from_signing_key(SigningKey::generate(&mut OsRng));
        let first_handshake =
            create_initiator_handshake(&first, "First device").expect("request should be signed");
        let (response, second_peer, second_code) =
            accept_initiator_handshake(&second, "Second device", first_handshake.request())
                .expect("valid request should be accepted");
        let (first_peer, first_code) = first_handshake
            .finish(&response)
            .expect("valid response should finish the handshake");

        assert_eq!(first_code, second_code);
        assert_eq!(first_code.len(), 6);
        assert!(first_code.bytes().all(|byte| byte.is_ascii_digit()));
        assert_eq!(first_peer.device_id, second.device_id);
        assert_eq!(second_peer.device_id, first.device_id);
    }

    #[test]
    fn handshake_rejects_a_modified_identity_name() {
        let first = DeviceIdentity::from_signing_key(SigningKey::generate(&mut OsRng));
        let second = DeviceIdentity::from_signing_key(SigningKey::generate(&mut OsRng));
        let handshake =
            create_initiator_handshake(&first, "First device").expect("request should be signed");
        let mut request = handshake.request().clone();
        request.device_name = "Impersonated device".to_string();

        assert!(accept_initiator_handshake(&second, "Second device", &request).is_err());
    }
}
