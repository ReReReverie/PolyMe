#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod feasibility;

use base64::{engine::general_purpose::STANDARD, Engine};
use tauri_plugin_dialog::DialogExt;

#[tauri::command]
fn fixture_preview() -> Result<String, String> {
    let jpeg = feasibility::fixture_jpeg()?;
    Ok(format!("data:image/jpeg;base64,{}", STANDARD.encode(jpeg)))
}

#[tauri::command]
async fn export_fixture(app: tauri::AppHandle) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let Some(file) = app
            .dialog()
            .file()
            .set_file_name("polyme-fixture.html")
            .blocking_save_file()
        else {
            return Ok(None);
        };
        let path = file.into_path().map_err(|error| error.to_string())?;
        let bytes = feasibility::export_fixture()?;
        std::fs::write(&path, bytes).map_err(|error| format!("Could not write export: {error}"))?;
        Ok(Some(path.display().to_string()))
    })
    .await
    .map_err(|error| error.to_string())?
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![fixture_preview, export_fixture])
        .run(tauri::generate_context!())
        .expect("failed to run PolyMe");
}
