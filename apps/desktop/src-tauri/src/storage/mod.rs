use std::path::Path;

use rusqlite::Connection;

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
    use super::{check_database, initialize_database};

    #[test]
    fn initializes_required_tables_idempotently() {
        let database_path =
            std::env::temp_dir().join(format!("dropzone-storage-{}.sqlite3", uuid::Uuid::new_v4()));

        initialize_database(&database_path).expect("database should initialize");
        initialize_database(&database_path).expect("initialization should be idempotent");
        check_database(&database_path).expect("database should pass readiness checks");

        std::fs::remove_file(database_path).expect("temporary database should be removed");
    }
}
