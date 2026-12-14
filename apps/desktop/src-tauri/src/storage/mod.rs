use std::path::Path;

use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;

#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    #[error("failed to create database directory: {0}")]
    CreateDirectory(#[from] std::io::Error),
    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("database integrity check failed: {0}")]
    IntegrityCheck(String),
    #[error("database schema is missing required table `{0}`")]
    MissingTable(&'static str),
    #[error("trusted device `{0}` does not exist")]
    TrustedDeviceNotFound(String),
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrustedDevice {
    pub device_id: String,
    pub device_name: String,
    pub public_key: String,
    pub trusted_at: String,
    pub last_seen_at: Option<String>,
}

#[derive(Clone, Debug)]
pub struct TrustedDeviceIdentity {
    pub device_name: String,
    pub public_key: String,
}

pub fn initialize_database(database_path: &Path) -> Result<(), StorageError> {
    if let Some(parent) = database_path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let mut connection = Connection::open(database_path)?;
    let transaction = connection.transaction()?;

    transaction.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS trusted_devices (
            device_id TEXT PRIMARY KEY NOT NULL,
            device_name TEXT NOT NULL,
            public_key TEXT NOT NULL UNIQUE,
            trusted_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
            last_seen_at TEXT
        );

        CREATE TABLE IF NOT EXISTS settings (
            key TEXT PRIMARY KEY NOT NULL,
            value TEXT NOT NULL,
            updated_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
        );
        ",
    )?;

    transaction.commit()?;
    Ok(())
}

pub fn add_trusted_device(
    database_path: &Path,
    device_id: &str,
    device_name: &str,
    public_key: &str,
) -> Result<(), StorageError> {
    let connection = Connection::open(database_path)?;
    connection.execute(
        "
        INSERT INTO trusted_devices (device_id, device_name, public_key)
        VALUES (?1, ?2, ?3)
        ON CONFLICT(device_id) DO UPDATE SET
            device_name = excluded.device_name,
            public_key = excluded.public_key
        ",
        (device_id, device_name, public_key),
    )?;
    Ok(())
}

pub fn list_trusted_devices(database_path: &Path) -> Result<Vec<TrustedDevice>, StorageError> {
    let connection = Connection::open(database_path)?;
    let mut statement = connection.prepare(
        "
        SELECT device_id, device_name, public_key, trusted_at, last_seen_at
        FROM trusted_devices
        ORDER BY device_name COLLATE NOCASE, device_id
        ",
    )?;
    let devices = statement
        .query_map([], |row| {
            Ok(TrustedDevice {
                device_id: row.get(0)?,
                device_name: row.get(1)?,
                public_key: row.get(2)?,
                trusted_at: row.get(3)?,
                last_seen_at: row.get(4)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(devices)
}

pub fn get_trusted_device_public_key(
    database_path: &Path,
    device_id: &str,
) -> Result<Option<String>, StorageError> {
    let connection = Connection::open(database_path)?;
    let public_key = connection
        .query_row(
            "SELECT public_key FROM trusted_devices WHERE device_id = ?1",
            [device_id],
            |row| row.get(0),
        )
        .optional()?;
    Ok(public_key)
}

pub fn get_trusted_device_identity(
    database_path: &Path,
    device_id: &str,
) -> Result<Option<TrustedDeviceIdentity>, StorageError> {
    let connection = Connection::open(database_path)?;
    let identity = connection
        .query_row(
            "SELECT device_name, public_key FROM trusted_devices WHERE device_id = ?1",
            [device_id],
            |row| {
                Ok(TrustedDeviceIdentity {
                    device_name: row.get(0)?,
                    public_key: row.get(1)?,
                })
            },
        )
        .optional()?;
    Ok(identity)
}

pub fn revoke_trusted_device(database_path: &Path, device_id: &str) -> Result<(), StorageError> {
    let connection = Connection::open(database_path)?;
    let deleted = connection.execute(
        "DELETE FROM trusted_devices WHERE device_id = ?1",
        [device_id],
    )?;
    if deleted == 0 {
        return Err(StorageError::TrustedDeviceNotFound(device_id.to_string()));
    }
    Ok(())
}

pub fn get_setting(database_path: &Path, key: &str) -> Result<Option<String>, StorageError> {
    let connection = Connection::open(database_path)?;
    let value = connection
        .query_row("SELECT value FROM settings WHERE key = ?1", [key], |row| {
            row.get(0)
        })
        .optional()?;
    Ok(value)
}

pub fn set_setting(database_path: &Path, key: &str, value: &str) -> Result<(), StorageError> {
    let connection = Connection::open(database_path)?;
    connection.execute(
        "
        INSERT INTO settings (key, value, updated_at)
        VALUES (?1, ?2, CURRENT_TIMESTAMP)
        ON CONFLICT(key) DO UPDATE SET
            value = excluded.value,
            updated_at = CURRENT_TIMESTAMP
        ",
        (key, value),
    )?;
    Ok(())
}

pub fn check_database(database_path: &Path) -> Result<(), StorageError> {
    let connection = Connection::open(database_path)?;
    let integrity: String = connection.query_row("PRAGMA integrity_check", [], |row| row.get(0))?;

    if integrity != "ok" {
        return Err(StorageError::IntegrityCheck(integrity));
    }

    for table in ["trusted_devices", "settings"] {
        let exists: bool = connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1)",
            [table],
            |row| row.get(0),
        )?;

        if !exists {
            return Err(StorageError::MissingTable(table));
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{
        StorageError, add_trusted_device, check_database, get_setting, get_trusted_device_identity,
        get_trusted_device_public_key, initialize_database, list_trusted_devices,
        revoke_trusted_device, set_setting,
    };

    #[test]
    fn initializes_required_tables_idempotently() {
        let database_path =
            std::env::temp_dir().join(format!("dropzone-storage-{}.sqlite3", uuid::Uuid::new_v4()));

        initialize_database(&database_path).expect("database should initialize");
        initialize_database(&database_path).expect("initialization should be idempotent");
        check_database(&database_path).expect("database should pass readiness checks");

        std::fs::remove_file(database_path).expect("temporary database should be removed");
    }

    #[test]
    fn trusted_devices_can_be_added_listed_and_revoked() {
        let database_path =
            std::env::temp_dir().join(format!("dropzone-trusted-{}.sqlite3", uuid::Uuid::new_v4()));
        initialize_database(&database_path).expect("database should initialize");

        add_trusted_device(&database_path, "device-a", "Laptop", "public-key-a")
            .expect("trusted device should be added");
        add_trusted_device(&database_path, "device-a", "Work laptop", "public-key-a")
            .expect("same device should be updated");
        let devices =
            list_trusted_devices(&database_path).expect("trusted devices should be listed");
        assert_eq!(devices.len(), 1);
        assert_eq!(devices[0].device_name, "Work laptop");
        assert_eq!(devices[0].public_key, "public-key-a");
        assert_eq!(
            get_trusted_device_public_key(&database_path, "device-a")
                .expect("trusted public key should be loaded"),
            Some("public-key-a".to_string())
        );
        assert_eq!(
            get_trusted_device_identity(&database_path, "device-a")
                .expect("trusted identity should be loaded")
                .expect("trusted device should exist")
                .device_name,
            "Work laptop"
        );

        revoke_trusted_device(&database_path, "device-a").expect("device should be revoked");
        assert_eq!(
            get_trusted_device_public_key(&database_path, "device-a")
                .expect("revoked public key lookup should succeed"),
            None
        );
        assert!(
            list_trusted_devices(&database_path)
                .expect("trusted devices should be listed")
                .is_empty()
        );
        assert!(matches!(
            revoke_trusted_device(&database_path, "device-a"),
            Err(StorageError::TrustedDeviceNotFound(_))
        ));

        std::fs::remove_file(database_path).expect("temporary database should be removed");
    }

    #[test]
    fn settings_can_be_saved_and_updated() {
        let database_path = std::env::temp_dir().join(format!(
            "dropzone-settings-{}.sqlite3",
            uuid::Uuid::new_v4()
        ));
        initialize_database(&database_path).expect("database should initialize");

        assert_eq!(
            get_setting(&database_path, "destination").expect("setting should be read"),
            None
        );
        set_setting(&database_path, "destination", "/tmp/dropzone")
            .expect("setting should be saved");
        set_setting(&database_path, "destination", "/tmp/dropzone-new")
            .expect("setting should be updated");

        assert_eq!(
            get_setting(&database_path, "destination").expect("setting should be read"),
            Some("/tmp/dropzone-new".to_string())
        );

        std::fs::remove_file(database_path).expect("temporary database should be removed");
    }
}
