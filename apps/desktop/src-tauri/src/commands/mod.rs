use std::path::PathBuf;

use serde::Serialize;
use tauri::State;

pub struct AppState {
    database_path: PathBuf,
}

impl AppState {
    pub fn new(database_path: PathBuf) -> Self {
        Self { database_path }
    }

    fn database_path(&self) -> &std::path::Path {
        &self.database_path
    }
}

#[derive(Serialize)]
pub struct ReadinessStatus {
    pub ready: bool,
    pub database: &'static str,
}

#[tauri::command]
pub fn check_app_ready(state: State<'_, AppState>) -> Result<ReadinessStatus, String> {
    crate::storage::check_database(state.database_path()).map_err(|error| error.to_string())?;

    Ok(ReadinessStatus {
        ready: true,
        database: "ok",
    })
}
