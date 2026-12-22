#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod conversion;
mod document;
mod export;
#[cfg(test)]
mod feasibility;
mod html_bundle;
mod html_render;
mod html_zip;
mod html_zip_css;
mod rebuild;

use document::{Asset, Assets, Preferences, Slot, Snapshot};
use export::{ExportSettings, PreparedExport, SizeEstimate};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};

#[derive(Default)]
struct Session {
    assets: Assets,
    preferences: Preferences,
    source_paths: Vec<(Slot, PathBuf)>,
    combined_file: Option<CombinedFile>,
    revision: u64,
    request: u64,
    cache: Option<CachedExport>,
}

#[derive(Clone)]
struct CombinedFile {
    path: PathBuf,
    fingerprint: [u8; 32],
}

impl CombinedFile {
    fn new(path: PathBuf, bytes: &[u8]) -> Self {
        Self {
            path,
            fingerprint: Sha256::digest(bytes).into(),
        }
    }

    fn replace(&self, bytes: &[u8], confirmed: bool) -> Result<Option<PathBuf>, String> {
        if !confirmed {
            return Ok(None);
        }
        let metadata = std::fs::symlink_metadata(&self.path)
            .map_err(|_| "The original file is missing. Create a copy instead.")?;
        if !metadata.is_file() || metadata.file_type().is_symlink() {
            return Err("The original is no longer a regular file. Create a copy instead.".into());
        }
        let current = document::read_limited(&self.path, 256 * 1024 * 1024)?;
        if <[u8; 32]>::from(Sha256::digest(&current)) != self.fingerprint {
            return Err(
                "The original changed outside PolyMe. Open it again or create a copy.".into(),
            );
        }
        document::write_atomic(&self.path, bytes)?;
        Ok(Some(self.path.clone()))
    }
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum SaveIntent {
    Copy,
    Replace,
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

    fn validate_path(self, path: &Path) -> Result<(), String> {
        if format_for_path(path).ok() != Some(self) {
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

fn check_destination(path: &Path, protected: &[(Slot, PathBuf)]) -> Result<(), String> {
    if path.exists() {
        let resolved = path
            .canonicalize()
            .map_err(|e| format!("Could not resolve destination: {e}"))?;
        if protected.iter().any(|(_, source)| {
            source
                .to_string_lossy()
                .eq_ignore_ascii_case(&resolved.to_string_lossy())
        }) {
            return Err("This source file is protected. Choose a different destination.".into());
        }
    }
    Ok(())
}

fn format_for_path(path: &Path) -> Result<ExportFormat, String> {
    match path
        .extension()
        .and_then(|value| value.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("jpg" | "jpeg") => Ok(ExportFormat::Jpeg),
        Some("pdf") => Ok(ExportFormat::Pdf),
        Some("html" | "htm") => Ok(ExportFormat::Html),
        _ => Err("Choose a JPG, PDF or HTML file.".into()),
    }
}

impl ExportFormat {
    fn slot(self) -> Slot {
        match self {
            Self::Jpeg => Slot::Jpeg,
            Self::Pdf => Slot::Pdf,
            Self::Html => Slot::Html,
        }
    }
}

enum LoadedFile {
    Combined(Assets, ExportFormat),
    Standalone(Slot, Asset),
}

impl LoadedFile {
    fn apply(
        self,
        assets: &mut Assets,
        preferences: &mut Preferences,
    ) -> (Option<ExportFormat>, String) {
        match self {
            Self::Combined(recovered, format) => {
                *assets = recovered;
                preferences.settings = ExportSettings::default();
                (Some(format), "Opened all three views.".into())
            }
            Self::Standalone(slot, asset) => {
                let label = match slot {
                    Slot::Jpeg => "JPEG",
                    Slot::Pdf => "PDF",
                    Slot::Html => "HTML",
                };
                let notice = format!("Loaded {} into the {label} slot.", asset.name);
                assets.replace(slot, asset);
                (None, notice)
            }
        }
    }
}

fn load_file(path: &Path, bytes: &[u8]) -> Result<LoadedFile, String> {
    let format = format_for_path(path)?;
    if export::looks_combined(bytes) {
        let extracted = export::unpack(bytes)?;
        let asset = |name: &str, bytes: Vec<u8>| Asset {
            name: name.into(),
            bytes: bytes.into(),
        };
        return Ok(LoadedFile::Combined(
            Assets {
                jpeg: Some(asset("Embedded image.jpg", extracted.jpeg)),
                pdf: Some(asset("Embedded document.pdf", extracted.pdf)),
                html: Some(asset("Embedded page.html", extracted.html)),
            },
            format,
        ));
    }
    if bytes.starts_with(&[0xff, 0xd8]) {
        if let Ok(end) = document::jpeg_end(bytes) {
            let tail = &bytes[end..];
            let tail = tail.strip_prefix(b"\n").unwrap_or(tail);
            if tail.starts_with(b"%PDF-") {
                return Err(
                    "This looks like a damaged PolyMe file. Choose an intact export.".into(),
                );
            }
        }
    }
    let slot = format.slot();
    if (bytes.starts_with(&[0xff, 0xd8]) && format != ExportFormat::Jpeg)
        || (bytes.starts_with(b"%PDF-") && format != ExportFormat::Pdf)
    {
        return Err("The file contents do not match its extension.".into());
    }
    let asset = document::import_asset(slot, filename(path)?, bytes)?;
    Ok(LoadedFile::Standalone(slot, asset))
}

fn open_selected(
    app: &AppHandle,
    path: PathBuf,
    required: Option<Slot>,
) -> Result<Snapshot, String> {
    const MAX_COMBINED: usize = 256 * 1024 * 1024;
    let zip_import = required == Some(Slot::Html)
        && path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"));
    let limit = if zip_import {
        html_zip::MAX_ZIP_BYTES
    } else {
        required.map_or(MAX_COMBINED, Slot::limit)
    };
    let bytes = document::read_limited(&path, limit)?;
    let loaded = if zip_import {
        let html = html_bundle::normalize(&bytes)?;
        LoadedFile::Standalone(
            Slot::Html,
            document::import_asset(Slot::Html, filename(&path)?, &html)?,
        )
    } else {
        load_file(&path, &bytes)?
    };
    if let Some(required) = required {
        if !matches!(&loaded, LoadedFile::Standalone(slot, _) if *slot == required) {
            return Err("Use Change contents to open a combined PolyMe export.".into());
        }
    }
    let slot = match &loaded {
        LoadedFile::Combined(..) => None,
        LoadedFile::Standalone(slot, _) => Some(*slot),
    };
    let protected = if slot.is_none() {
        None
    } else {
        Some(
            path.canonicalize()
                .map_err(|e| format!("Could not resolve source: {e}"))?,
        )
    };
    let (mut assets, mut preferences, revision) = {
        let state = session(app)?;
        (state.assets.clone(), state.preferences, state.revision)
    };
    let (format, mut notice) = loaded.apply(&mut assets, &mut preferences);
    if format.is_some() {
        notice = format!("Opened {} with all three views.", filename(&path)?);
    }
    let mut snapshot = document::snapshot(&assets, preferences, Some(notice))?;
    snapshot.opened_format = format;
    let mut state = session(app)?;
    if state.revision != revision {
        return Err("The editor changed during import. Choose the file again.".into());
    }
    state.assets = assets;
    state.preferences = preferences;
    if slot.is_none() {
        state.source_paths.clear();
        state.combined_file = Some(CombinedFile::new(path, &bytes));
    } else if let (Some(slot), Some(path)) = (slot, protected) {
        state.source_paths.retain(|(existing, _)| *existing != slot);
        state.source_paths.push((slot, path));
    }
    state.invalidate();
    Ok(snapshot)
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
            Slot::Html => ("Offline HTML or ZIP", &["html", "htm", "zip"]),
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
        open_selected(&app, path, Some(slot)).map(Some)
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
async fn open_file(app: AppHandle) -> Result<Option<Snapshot>, String> {
    blocking(move || {
        let Some(file) = app
            .dialog()
            .file()
            .add_filter("HTML, PDF and JPEG", &["html", "htm", "pdf", "jpg", "jpeg"])
            .blocking_pick_file()
        else {
            return Ok(None);
        };
        let path = file.into_path().map_err(|e| e.to_string())?;
        open_selected(&app, path, None).map(Some)
    })
    .await
}

#[tauri::command]
async fn export_project(
    app: AppHandle,
    preferences: Preferences,
    format: ExportFormat,
    save_intent: Option<SaveIntent>,
) -> Result<Option<String>, String> {
    blocking(move || {
        preferences.validate()?;
        let (tracked, revision) = {
            let state = session(&app)?;
            (state.combined_file.clone(), state.revision)
        };
        if save_intent.is_some() && tracked.is_none() {
            return Err("Open or save a combined file first.".into());
        }
        let prepared = prepare_cached(&app, preferences.settings)?;
        let path = if let Some(SaveIntent::Replace) = save_intent {
            let original = tracked.as_ref().ok_or("Open a combined file first.")?;
            let confirmed = app
                .dialog()
                .message(format!(
                    "Replace this combined file with the current edits?\n{}",
                    original.path.display()
                ))
                .title("Replace original")
                .buttons(MessageDialogButtons::OkCancel)
                .blocking_show();
            if !confirmed {
                return Ok(None);
            }
            original.path.clone()
        } else {
            let (name, directory) = match &tracked {
                Some(original) => {
                    let path = &original.path;
                    let name = if matches!(save_intent, Some(SaveIntent::Copy)) {
                        let stem = path.file_stem().ok_or("Choose a valid filename.")?;
                        let extension = path.extension().ok_or("Choose a valid extension.")?;
                        format!(
                            "{}-copy.{}",
                            stem.to_string_lossy(),
                            extension.to_string_lossy()
                        )
                    } else {
                        filename(&path.with_extension(format.extension()))?
                    };
                    (name, path.parent().map(Path::to_path_buf))
                }
                None => (format.suggested_name(&session(&app)?.assets), None),
            };
            let default_format = if matches!(save_intent, Some(SaveIntent::Copy)) {
                tracked
                    .as_ref()
                    .map(|file| format_for_path(&file.path))
                    .transpose()?
                    .unwrap_or(format)
            } else {
                format
            };
            let extensions: &[&str] = match default_format {
                ExportFormat::Jpeg => &["jpg", "jpeg", "pdf", "html", "htm"],
                ExportFormat::Pdf => &["pdf", "jpg", "jpeg", "html", "htm"],
                ExportFormat::Html => &["html", "htm", "jpg", "jpeg", "pdf"],
            };
            let mut dialog = app
                .dialog()
                .file()
                .add_filter("HTML, PDF and JPEG", extensions)
                .set_file_name(name);
            if let Some(directory) = directory {
                dialog = dialog.set_directory(directory);
            }
            let Some(file) = dialog.blocking_save_file() else {
                return Ok(None);
            };
            let path = file.into_path().map_err(|e| e.to_string())?;
            format_for_path(&path)?.validate_path(&path)?;
            path
        };
        let mut state = session(&app)?;
        if state.revision != revision {
            return Err("The editor changed during save. Try again.".into());
        }
        check_destination(&path, &state.source_paths)?;
        match save_intent {
            Some(SaveIntent::Replace) => {
                tracked
                    .as_ref()
                    .ok_or("Open a combined file first.")?
                    .replace(&prepared.bytes, true)?;
            }
            Some(SaveIntent::Copy) => document::write_new_atomic(&path, &prepared.bytes)?,
            None => document::write_atomic(&path, &prepared.bytes)?,
        }
        state.preferences = preferences;
        state.combined_file = Some(CombinedFile::new(path.clone(), &prepared.bytes));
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
            open_file,
            export_project
        ])
        .run(tauri::generate_context!())
        .expect("failed to run PolyMe");
}

#[cfg(test)]
mod tests {
    use super::*;
    use export::ExportMode;
    use std::fmt::Write as _;

    fn sample_pdf() -> Vec<u8> {
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] >>",
        ];
        let mut pdf = String::from("%PDF-1.4\n");
        let mut offsets = Vec::new();
        for (index, object) in objects.iter().enumerate() {
            offsets.push(pdf.len());
            writeln!(&mut pdf, "{} 0 obj\n{object}\nendobj", index + 1).unwrap();
        }
        let xref = pdf.len();
        pdf.push_str("xref\n0 4\n0000000000 65535 f \n");
        for offset in offsets {
            writeln!(&mut pdf, "{offset:010} 00000 n ").unwrap();
        }
        write!(
            &mut pdf,
            "trailer\n<< /Size 4 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n"
        )
        .unwrap();
        pdf.into_bytes()
    }

    #[test]
    fn combined_open_replace_and_export_reopen() {
        let jpeg = crate::feasibility::fixture_jpeg().unwrap();
        let pdf = sample_pdf();
        let html = b"<!doctype html><p>Original</p>";
        let prepared = export::prepare(&jpeg, &pdf, html, ExportSettings::default()).unwrap();
        assert_eq!(prepared.estimate.total_bytes, prepared.bytes.len());
        for (path, expected) in [
            ("report.JPG", ExportFormat::Jpeg),
            ("report.pdf", ExportFormat::Pdf),
            ("report.html", ExportFormat::Html),
        ] {
            let mut assets = Assets::default();
            let mut preferences = Preferences::default();
            preferences.settings.mode = ExportMode::Custom;
            let (format, _) = load_file(Path::new(path), &prepared.bytes)
                .unwrap()
                .apply(&mut assets, &mut preferences);
            assert_eq!(format, Some(expected));
            assert_eq!(preferences.settings, ExportSettings::default());
            let before = assets.clone();
            load_file(Path::new("new.html"), b"<!doctype html><p>New</p>")
                .unwrap()
                .apply(&mut assets, &mut preferences);
            assert_eq!(
                assets.jpeg.as_ref().unwrap().bytes,
                before.jpeg.unwrap().bytes
            );
            assert_eq!(
                assets.pdf.as_ref().unwrap().bytes,
                before.pdf.unwrap().bytes
            );
            assert_eq!(
                assets.html.as_ref().unwrap().bytes.as_ref(),
                b"<!doctype html><p>New</p>"
            );
            let complete = assets.complete().unwrap();
            let output = export::prepare(
                complete.jpeg,
                complete.pdf,
                complete.html,
                preferences.settings,
            )
            .unwrap();
            assert_eq!(output.estimate.total_bytes, output.bytes.len());
            assert!(export::unpack(&output.bytes).is_ok());
        }
        assert!(load_file(
            Path::new("broken.jpg"),
            &prepared.bytes[..prepared.bytes.len() / 2]
        )
        .is_err());
    }

    #[test]
    fn standalone_open_preserves_other_slots_and_settings() {
        let jpeg = crate::feasibility::fixture_jpeg().unwrap();
        let pdf = sample_pdf();
        let mut assets = Assets::default();
        let mut preferences = Preferences::default();
        preferences.settings.mode = ExportMode::Custom;
        for (path, bytes) in [
            ("photo.jpg", jpeg.as_slice()),
            ("paper.pdf", pdf.as_slice()),
            ("page.html", b"<p>Original</p>".as_slice()),
        ] {
            let (format, _) = load_file(Path::new(path), bytes)
                .unwrap()
                .apply(&mut assets, &mut preferences);
            assert!(format.is_none());
        }
        let before = assets.clone();
        assert!(load_file(Path::new("bad.html"), b"<script>bad()</script>").is_err());
        load_file(Path::new("new.pdf"), &pdf)
            .unwrap()
            .apply(&mut assets, &mut preferences);
        assert_eq!(
            assets.jpeg.as_ref().unwrap().bytes,
            before.jpeg.unwrap().bytes
        );
        assert_eq!(
            assets.html.as_ref().unwrap().bytes,
            before.html.unwrap().bytes
        );
        assert_eq!(preferences.settings.mode, ExportMode::Custom);
    }

    #[test]
    fn jpeg_with_a_combined_pdf_tail_is_not_imported_as_a_photo() {
        let mut jpeg = crate::feasibility::fixture_jpeg().unwrap();
        jpeg.extend_from_slice(b"\n%PDF-1.7\n<!doctype html>");
        assert!(load_file(Path::new("damaged.jpg"), &jpeg).is_err());
    }

    #[test]
    fn replacing_requires_confirmation_and_unchanged_original() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("report.HTM");
        std::fs::write(&path, b"original").unwrap();
        let original = CombinedFile::new(path.clone(), b"original");
        assert!(original.replace(b"edits", false).unwrap().is_none());
        assert_eq!(std::fs::read(&path).unwrap(), b"original");
        assert_eq!(
            original.replace(b"edits", true).unwrap(),
            Some(path.clone())
        );
        assert_eq!(std::fs::read(&path).unwrap(), b"edits");
        assert!(original.replace(b"stale edits", true).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"edits");
        std::fs::remove_file(&path).unwrap();
        assert!(original.replace(b"edits", true).is_err());
        assert!(!path.exists());
    }

    #[test]
    fn copy_never_clobbers_existing_files() {
        let directory = tempfile::tempdir().unwrap();
        let original = directory.path().join("report.pdf");
        let copy = directory.path().join("report-copy.pdf");
        std::fs::write(&original, b"original").unwrap();
        document::write_new_atomic(&copy, b"edits").unwrap();
        assert!(document::write_new_atomic(&original, b"edits").is_err());
        assert!(document::write_new_atomic(&copy, b"more edits").is_err());
        assert_eq!(std::fs::read(original).unwrap(), b"original");
        assert_eq!(std::fs::read(copy).unwrap(), b"edits");
    }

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
