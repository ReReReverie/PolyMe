#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod document;
mod export;
#[cfg(test)]
mod feasibility;
mod rebuild;

use document::{Assets, Preferences, Slot, Snapshot, MAX_PROJECT};
use export::{ExportSettings, PreparedExport, SizeEstimate};
use serde::Deserialize;
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::DialogExt;

#[derive(Default)]
struct Session {
    assets: Assets,
    preferences: Preferences,
    protected_legacy: Vec<PathBuf>,
    revision: u64,
    request: u64,
    cache: Option<CachedExport>,
}

struct CachedExport {
    revision: u64,
    settings: ExportSettings,
    prepared: Arc<PreparedExport>,
}

impl Session {
    fn invalidate(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        self.request = self.request.wrapping_add(1);
        self.cache = None;
    }

    fn cached(&self, settings: ExportSettings) -> Option<Arc<PreparedExport>> {
        self.cache
            .as_ref()
            .filter(|entry| entry.revision == self.revision && entry.settings == settings)
            .map(|entry| Arc::clone(&entry.prepared))
    }

    fn is_current(&self, revision: u64, request: u64) -> bool {
        self.revision == revision && self.request == request
    }

    fn publish(
        &mut self,
        revision: u64,
        request: u64,
        settings: ExportSettings,
        prepared: Arc<PreparedExport>,
    ) -> Result<Arc<PreparedExport>, String> {
        if !self.is_current(revision, request) {
            return Err("Export inputs changed. Estimate again.".into());
        }
        self.cache = Some(CachedExport {
            revision,
            settings,
            prepared: Arc::clone(&prepared),
        });
        Ok(prepared)
    }
}

#[derive(Default)]
struct Editor(Mutex<Session>, Mutex<()>);

#[derive(Clone, Copy, Debug, Deserialize, serde::Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum ExportFormat {
    Jpeg,
    Pdf,
    Html,
}

impl ExportFormat {
    fn extension(self) -> &'static str {
        match self {
            Self::Jpeg => "jpg",
            Self::Pdf => "pdf",
            Self::Html => "html",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Jpeg => "JPEG",
            Self::Pdf => "PDF",
            Self::Html => "HTML",
        }
    }

    fn validate_path(self, path: &Path) -> Result<(), String> {
        let extension = path
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or("");
        if !extension.eq_ignore_ascii_case(self.extension()) {
            return Err(format!(
                "Use the .{} extension for this export format. Choose a new name in Save As.",
                self.extension()
            ));
        }
        let previous = path
            .file_stem()
            .and_then(|stem| Path::new(stem).extension())
            .and_then(|value| value.to_str())
            .unwrap_or("");
        if ["jpg", "jpeg", "pdf", "html", "htm", "polyme"]
            .iter()
            .any(|ext| previous.eq_ignore_ascii_case(ext))
        {
            return Err("Remove the extra file extension and choose the name again.".into());
        }
        Ok(())
    }

    fn suggested_name(self, assets: &Assets) -> String {
        let mut number = 1;
        loop {
            let suffix = if number == 1 {
                String::new()
            } else {
                format!("-{number}")
            };
            let name = format!("PolyMe-export{suffix}.{}", self.extension());
            if [&assets.jpeg, &assets.pdf, &assets.html]
                .into_iter()
                .flatten()
                .all(|asset| !asset.name.eq_ignore_ascii_case(&name))
            {
                return name;
            }
            number += 1;
        }
    }
}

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

fn prepare_cached(
    app: &AppHandle,
    settings: ExportSettings,
) -> Result<Arc<PreparedExport>, String> {
    settings.validate()?;
    let (assets, revision, request) = {
        let mut state = session(app)?;
        state.assets.complete()?;
        state.request = state.request.wrapping_add(1);
        if let Some(prepared) = state.cached(settings) {
            return Ok(prepared);
        }
        (state.assets.clone(), state.revision, state.request)
    };
    // Serialize expensive work independently of the session lock.
    let editor = app.state::<Editor>();
    let _gate = editor
        .inner()
        .1
        .lock()
        .map_err(|_| "Export preparation is unavailable.")?;
    {
        let state = session(app)?;
        if !state.is_current(revision, request) {
            return Err("Export inputs changed. Estimate again.".into());
        }
    }
    let complete = assets.complete()?;
    let prepared = Arc::new(export::prepare(
        complete.jpeg,
        complete.pdf,
        complete.html,
        settings,
    )?);
    let mut state = session(app)?;
    state.publish(revision, request, settings, prepared)
}

#[tauri::command]
async fn estimate_export(app: AppHandle, settings: ExportSettings) -> Result<SizeEstimate, String> {
    blocking(move || Ok(prepare_cached(&app, settings)?.estimate)).await
}

#[tauri::command]
async fn initial(app: AppHandle) -> Result<Snapshot, String> {
    blocking(move || {
        let (assets, preferences) = {
            let state = session(&app)?;
            (state.assets.clone(), state.preferences)
        };
        document::snapshot(&assets, preferences, None)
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
        let (mut assets, preferences, revision) = {
            let state = session(&app)?;
            (state.assets.clone(), state.preferences, state.revision)
        };
        assets.replace(slot, asset);
        let snapshot = document::snapshot(&assets, preferences, None)?;
        let mut state = session(&app)?;
        if state.revision != revision {
            return Err("The project changed during import. Choose the file again.".into());
        }
        state.assets = assets;
        state.invalidate();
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
        state.invalidate();
        Ok(Some(snapshot))
    }).await
}

#[tauri::command]
async fn save_project(app: AppHandle, preferences: Preferences) -> Result<Option<String>, String> {
    blocking(move || {
        preferences.validate()?;
        let assets = session(&app)?.assets.clone();
        let Some(file) = app
            .dialog()
            .file()
            .add_filter("PolyMe project", &["polyme"])
            .set_file_name("PolyMe-project.polyme")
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
    format: ExportFormat,
) -> Result<Option<String>, String> {
    blocking(move || {
        preferences.validate()?;
        let prepared = prepare_cached(&app, preferences.settings)?;
        let name = format.suggested_name(&session(&app)?.assets);
        let Some(file) = app
            .dialog()
            .file()
            .add_filter(format.label(), &[format.extension()])
            .set_file_name(name)
            .blocking_save_file()
        else {
            return Ok(None);
        };
        let path = file.into_path().map_err(|e| e.to_string())?;
        format.validate_path(&path)?;
        check_destination(&path, &session(&app)?.protected_legacy)?;
        document::write_atomic(&path, &prepared.bytes)?;
        session(&app)?.preferences = preferences;
        Ok(Some(path.display().to_string()))
    })
    .await
}

fn main() {
    tauri::Builder::default()
        .manage(Editor::default())
        .manage(rebuild::Rebuilder::default())
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            initial,
            estimate_export,
            rebuild::pick_rebuild_source,
            rebuild::rebuild_file,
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

#[cfg(test)]
mod tests {
    use super::*;
    use export::ExportMode;

    #[test]
    fn export_formats_require_matching_single_suffix() {
        for format in [ExportFormat::Jpeg, ExportFormat::Pdf, ExportFormat::Html] {
            let extension = format.extension();
            assert!(format
                .validate_path(Path::new(&format!("report.{extension}")))
                .is_ok());
            assert!(format
                .validate_path(Path::new(&format!("report.{}", extension.to_uppercase())))
                .is_ok());
            assert!(format.validate_path(Path::new("report")).is_err());
            assert!(format.validate_path(Path::new("report.txt")).is_err());
            assert!(format
                .validate_path(Path::new(&format!("report.pdf.{extension}")))
                .is_err());
        }
        assert!(ExportFormat::Pdf
            .validate_path(Path::new("report.jpg"))
            .is_err());
        assert!(ExportFormat::Html
            .validate_path(Path::new("report.html.pdf"))
            .is_err());
    }

    #[test]
    fn suggested_name_avoids_source_names() {
        let assets = Assets {
            html: Some(document::Asset {
                name: "POLYME-EXPORT.HTML".into(),
                bytes: Arc::from([]),
            }),
            ..Assets::default()
        };
        assert_eq!(
            ExportFormat::Html.suggested_name(&assets),
            "PolyMe-export-2.html"
        );
        assert_eq!(
            ExportFormat::Jpeg.suggested_name(&assets),
            "PolyMe-export.jpg"
        );
        assert_eq!(
            ExportFormat::Pdf.suggested_name(&assets),
            "PolyMe-export.pdf"
        );
    }

    fn prepared() -> Arc<PreparedExport> {
        Arc::new(PreparedExport {
            bytes: vec![1],
            estimate: SizeEstimate {
                total_bytes: 1,
                jpeg_bytes: 1,
                pdf_bytes: 0,
                html_bytes: 0,
                overhead_bytes: 0,
            },
        })
    }

    #[test]
    fn cache_is_keyed_and_stale_work_cannot_replace_it() {
        let mut session = Session::default();
        let settings = ExportSettings::default();
        let custom = ExportSettings {
            mode: ExportMode::Custom,
            ..settings
        };
        let first = prepared();
        session.publish(0, 0, settings, Arc::clone(&first)).unwrap();
        assert!(Arc::ptr_eq(&session.cached(settings).unwrap(), &first));
        assert!(session.cached(custom).is_none());

        session.request += 1;
        let second = prepared();
        session.publish(0, 1, custom, Arc::clone(&second)).unwrap();
        assert!(session.publish(0, 0, settings, first).is_err());
        assert!(Arc::ptr_eq(&session.cached(custom).unwrap(), &second));

        session.invalidate();
        assert!(session.cached(custom).is_none());
        assert!(session.publish(0, 1, custom, second).is_err());
    }
}
