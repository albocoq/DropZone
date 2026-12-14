use std::path::Path;

use rusqlite::Connection;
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
        StorageError, add_trusted_device, check_database, initialize_database,
        list_trusted_devices, revoke_trusted_device,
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

        revoke_trusted_device(&database_path, "device-a").expect("device should be revoked");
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
}
