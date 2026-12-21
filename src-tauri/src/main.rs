#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod document;
mod export;
#[allow(dead_code)]
mod feasibility;

use document::{Fields, MAX_JPEG, MAX_PROJECT};
use serde::Serialize;
use std::sync::Mutex;
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::DialogExt;

struct Editor(Mutex<Vec<u8>>);

#[derive(Serialize)]
struct Loaded {
    fields: Fields,
    preview: String,
}

fn current(app: &AppHandle) -> Result<Vec<u8>, String> {
    app.state::<Editor>()
        .0
        .lock()
        .map(|image| image.clone())
        .map_err(|_| "Editor state is unavailable.".into())
}

fn replace(app: &AppHandle, image: Vec<u8>) -> Result<(), String> {
    *app.state::<Editor>()
        .0
        .lock()
        .map_err(|_| "Editor state is unavailable.")? = image;
    Ok(())
}

async fn blocking<T: Send + 'static>(
    task: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(task)
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn initial(app: AppHandle) -> Result<Loaded, String> {
    blocking(move || {
        Ok(Loaded {
            fields: Fields::default(),
            preview: document::preview(&current(&app)?)?,
        })
    })
    .await
}

#[tauri::command]
async fn import_image(app: AppHandle) -> Result<Option<String>, String> {
    blocking(move || {
        let Some(file) = app
            .dialog()
            .file()
            .add_filter("JPEG image", &["jpg", "jpeg"])
            .blocking_pick_file()
        else {
            return Ok(None);
        };
        let path = file.into_path().map_err(|e| e.to_string())?;
        let image = document::import_jpeg(&document::read_limited(&path, MAX_JPEG)?)?;
        let preview = document::preview(&image)?;
        replace(&app, image)?;
        Ok(Some(preview))
    })
    .await
}

#[tauri::command]
async fn open_project(app: AppHandle) -> Result<Option<Loaded>, String> {
    blocking(move || {
        let Some(file) = app
            .dialog()
            .file()
            .add_filter("PolyMe project", &["polyme"])
            .blocking_pick_file()
        else {
            return Ok(None);
        };
        let path = file.into_path().map_err(|e| e.to_string())?;
        let (fields, image) = document::deserialize(&document::read_limited(&path, MAX_PROJECT)?)?;
        let preview = document::preview(&image)?;
        replace(&app, image)?;
        Ok(Some(Loaded { fields, preview }))
    })
    .await
}

#[tauri::command]
async fn save_project(app: AppHandle, fields: Fields) -> Result<Option<String>, String> {
    blocking(move || {
        fields.validate()?;
        let Some(file) = app
            .dialog()
            .file()
            .add_filter("PolyMe project", &["polyme"])
            .set_file_name("portfolio.polyme")
            .blocking_save_file()
        else {
            return Ok(None);
        };
        let path = file.into_path().map_err(|e| e.to_string())?;
        let bytes = document::serialize(fields, &current(&app)?)?;
        document::write_atomic(&path, &bytes)?;
        Ok(Some(path.display().to_string()))
    })
    .await
}

#[tauri::command]
async fn export_project(app: AppHandle, fields: Fields) -> Result<Option<String>, String> {
    blocking(move || {
        fields.validate()?;
        let Some(file) = app
            .dialog()
            .file()
            .set_file_name("portfolio.html")
            .blocking_save_file()
        else {
            return Ok(None);
        };
        let path = file.into_path().map_err(|e| e.to_string())?;
        let bytes = export::export(&current(&app)?, &fields)?;
        document::write_atomic(&path, &bytes)?;
        Ok(Some(path.display().to_string()))
    })
    .await
}

fn main() {
    let fixture = feasibility::fixture_jpeg().expect("Could not initialize synthetic fixture");
    tauri::Builder::default()
        .manage(Editor(Mutex::new(fixture)))
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            initial,
            import_image,
            open_project,
            save_project,
            export_project
        ])
        .run(tauri::generate_context!())
        .expect("failed to run PolyMe");
}
