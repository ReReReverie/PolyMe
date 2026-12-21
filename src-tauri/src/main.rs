#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod document;
mod export;
#[cfg(test)]
mod feasibility;

use document::{Assets, Preferences, Slot, Snapshot, MAX_PROJECT};
use std::{
    path::{Path, PathBuf},
    sync::Mutex,
};
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::DialogExt;

#[derive(Default)]
struct Session {
    assets: Assets,
    preferences: Preferences,
    protected_legacy: Vec<PathBuf>,
}

#[derive(Default)]
struct Editor(Mutex<Session>);

fn session(app: &AppHandle) -> Result<std::sync::MutexGuard<'_, Session>, String> {
    app.state::<Editor>()
        .inner()
        .0
        .lock()
        .map_err(|_| "Editor state is unavailable.".into())
}

async fn blocking<T: Send + 'static>(
    task: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(task)
        .await
        .map_err(|e| e.to_string())?
}

fn filename(path: &Path) -> Result<String, String> {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .ok_or_else(|| "Choose a file with a valid name.".into())
}

fn check_destination(path: &Path, protected: &[PathBuf]) -> Result<(), String> {
    if path.exists() {
        let resolved = path
            .canonicalize()
            .map_err(|e| format!("Could not resolve destination: {e}"))?;
        if protected.iter().any(|source| {
            source
                .to_string_lossy()
                .eq_ignore_ascii_case(&resolved.to_string_lossy())
        }) {
            return Err(
                "The original legacy project is protected. Choose a different destination.".into(),
            );
        }
    }
    Ok(())
}

#[tauri::command]
async fn initial(app: AppHandle) -> Result<Snapshot, String> {
    blocking(move || {
        let state = session(&app)?;
        document::snapshot(&state.assets, state.preferences, None)
    })
    .await
}

async fn import_slot(app: AppHandle, slot: Slot) -> Result<Option<Snapshot>, String> {
    blocking(move || {
        let (label, extensions): (&str, &[&str]) = match slot {
            Slot::Jpeg => ("JPEG image", &["jpg", "jpeg"]),
            Slot::Pdf => ("PDF document", &["pdf"]),
            Slot::Html => ("Offline HTML", &["html", "htm"]),
        };
        let Some(file) = app
            .dialog()
            .file()
            .add_filter(label, extensions)
            .blocking_pick_file()
        else {
            return Ok(None);
        };
        let path = file.into_path().map_err(|e| e.to_string())?;
        let bytes = document::read_limited(&path, slot.limit())?;
        let asset = document::import_asset(slot, filename(&path)?, &bytes)?;
        let mut state = session(&app)?;
        let mut assets = state.assets.clone();
        assets.replace(slot, asset);
        let snapshot = document::snapshot(&assets, state.preferences, None)?;
        state.assets = assets;
        Ok(Some(snapshot))
    })
    .await
}

#[tauri::command]
async fn import_image(app: AppHandle) -> Result<Option<Snapshot>, String> {
    import_slot(app, Slot::Jpeg).await
}

#[tauri::command]
async fn import_pdf(app: AppHandle) -> Result<Option<Snapshot>, String> {
    import_slot(app, Slot::Pdf).await
}

#[tauri::command]
async fn import_html(app: AppHandle) -> Result<Option<Snapshot>, String> {
    import_slot(app, Slot::Html).await
}

#[tauri::command]
async fn open_project(app: AppHandle) -> Result<Option<Snapshot>, String> {
    blocking(move || {
        let Some(file) = app.dialog().file().add_filter("PolyMe project", &["polyme"]).blocking_pick_file() else {
            return Ok(None);
        };
        let path = file.into_path().map_err(|e| e.to_string())?;
        let restored = document::deserialize(&document::read_limited(&path, MAX_PROJECT)?)?;
        let legacy_path = if restored.legacy {
            Some(path.canonicalize().map_err(|e| format!("Could not protect the original project: {e}"))?)
        } else { None };
        let notice = restored.legacy.then(|| "Legacy project recovered with its JPEG and viewer preferences. The original is protected. Save the new project under a different name; legacy title and description remain in the original.".into());
        let snapshot = document::snapshot(&restored.assets, restored.preferences, notice)?;
        let mut state = session(&app)?;
        if let Some(path) = legacy_path {
            state.protected_legacy.push(path);
        }
        state.assets = restored.assets;
        state.preferences = restored.preferences;
        Ok(Some(snapshot))
    }).await
}

#[tauri::command]
async fn save_project(app: AppHandle, preferences: Preferences) -> Result<Option<String>, String> {
    blocking(move || {
        let assets = session(&app)?.assets.clone();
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
        check_destination(&path, &session(&app)?.protected_legacy)?;
        let bytes = document::serialize(&assets, preferences)?;
        document::write_atomic(&path, &bytes)?;
        session(&app)?.preferences = preferences;
        Ok(Some(path.display().to_string()))
    })
    .await
}

#[tauri::command]
async fn export_project(
    app: AppHandle,
    preferences: Preferences,
) -> Result<Option<String>, String> {
    blocking(move || {
        let assets = session(&app)?.assets.clone();
        let complete = assets.complete()?;
        let Some(file) = app
            .dialog()
            .file()
            .set_file_name("portfolio.html")
            .blocking_save_file()
        else {
            return Ok(None);
        };
        let path = file.into_path().map_err(|e| e.to_string())?;
        check_destination(&path, &session(&app)?.protected_legacy)?;
        let bytes = export::export(complete.jpeg, complete.pdf, complete.html)?;
        document::write_atomic(&path, &bytes)?;
        session(&app)?.preferences = preferences;
        Ok(Some(path.display().to_string()))
    })
    .await
}

fn main() {
    tauri::Builder::default()
        .manage(Editor::default())
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            initial,
            import_image,
            import_pdf,
            import_html,
            open_project,
            save_project,
            export_project
        ])
        .run(tauri::generate_context!())
        .expect("failed to run PolyMe");
}
