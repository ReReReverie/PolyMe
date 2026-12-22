use crate::conversion::Converted;
use crate::ExportFormat as Format;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    sync::Mutex,
};
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};

const MAX_BYTES: usize = 256 * 1024 * 1024;

impl Format {
    fn from_path(path: &Path) -> Result<Self, String> {
        match path
            .extension()
            .and_then(|s| s.to_str())
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("jpg" | "jpeg") => Ok(Self::Jpeg),
            Some("pdf") => Ok(Self::Pdf),
            Some("html" | "htm") => Ok(Self::Html),
            _ => Err("Choose a JPG, PDF or HTML file.".into()),
        }
    }
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Copy,
    Replace,
}

#[derive(Clone)]
struct Selected {
    path: PathBuf,
    fingerprint: [u8; 32],
    format: Format,
    kind: Kind,
}

#[derive(Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Combined,
    Standalone,
}

#[derive(Default)]
pub struct Rebuilder(Mutex<Option<Selected>>);

#[derive(Serialize)]
pub struct SourceInfo {
    name: String,
    bytes: usize,
    format: Format,
    kind: Kind,
}

fn read_regular(path: &Path) -> Result<Vec<u8>, String> {
    let metadata =
        std::fs::symlink_metadata(path).map_err(|e| format!("Could not inspect source: {e}"))?;
    if !metadata.is_file() || metadata.file_type().is_symlink() || metadata.len() > MAX_BYTES as u64
    {
        return Err("Choose a regular file no larger than 256 MiB. Links are unsupported.".into());
    }
    crate::document::read_limited(path, MAX_BYTES)
}

fn validate(bytes: &[u8]) -> Result<(), String> {
    if !bytes.starts_with(&[0xff, 0xd8, 0xff, 0xfe]) {
        return Err("Choose an intact PolyMe export.".into());
    }
    let end = crate::document::jpeg_end(bytes)?;
    if !bytes
        .get(6..)
        .is_some_and(|b| b.starts_with(b"%PDF-1.7\n<!doctype html>"))
        || !bytes[..end]
            .windows(b"application/octet-stream".len())
            .any(|w| w == b"application/octet-stream")
        || !bytes[..end]
            .windows(b"</html><!--".len())
            .any(|w| w == b"</html><!--")
        || !bytes.ends_with(b"%%EOF\n") && !bytes.ends_with(b"%%EOF")
    {
        return Err("Choose an intact PolyMe export containing JPG, PDF and HTML views.".into());
    }
    let marker = b"startxref\n";
    let index = bytes
        .windows(marker.len())
        .rposition(|w| w == marker)
        .ok_or("Choose an intact PolyMe export with a valid embedded PDF.")?
        + marker.len();
    let offset: usize = std::str::from_utf8(&bytes[index..])
        .ok()
        .and_then(|s| s.lines().next())
        .and_then(|s| s.parse().ok())
        .ok_or("Choose an intact PolyMe export with a valid embedded PDF.")?;
    if offset
        .checked_add(6)
        .and_then(|n| bytes.get(n..))
        .is_none_or(|tail| !tail.starts_with(b"xref\n"))
    {
        return Err("Choose an intact PolyMe export with a valid embedded PDF.".into());
    }
    Ok(())
}

fn classify(format: Format, bytes: &[u8]) -> Result<Kind, String> {
    if crate::export::looks_combined(bytes) {
        validate(bytes)?;
        return Ok(Kind::Combined);
    }
    if bytes.starts_with(&[0xff, 0xd8]) {
        // A combined export starts as JPEG and contains additional views after its end marker.
        let end = crate::document::jpeg_end(bytes)?;
        let tail = &bytes[end..];
        let tail = tail.strip_prefix(b"\n").unwrap_or(tail);
        if tail.starts_with(b"%PDF-") {
            return Err("This file may be a damaged PolyMe export. Choose an intact copy.".into());
        }
    }
    match format {
        Format::Jpeg => {
            if bytes.len() > crate::document::MAX_JPEG {
                return Err("Choose a JPG no larger than 12 MiB.".into());
            }
            crate::document::decode_jpeg(bytes)?;
        }
        Format::Pdf => {
            if !bytes.starts_with(b"%PDF-") {
                return Err("The file content does not match its PDF extension.".into());
            }
            crate::export::validate_pdf(bytes)?;
        }
        Format::Html => {
            let text =
                std::str::from_utf8(bytes).map_err(|_| "Save the HTML as UTF-8 and try again.")?;
            if !text
                .trim_start_matches('\u{feff}')
                .trim_start()
                .starts_with('<')
            {
                return Err("The file content does not match its HTML extension.".into());
            }
            crate::export::validate_html(bytes)?;
        }
    }
    Ok(Kind::Standalone)
}

fn validate_conversion(source: &Selected, format: Format, action: Action) -> Result<(), String> {
    if source.kind == Kind::Standalone {
        if matches!(action, Action::Replace) {
            return Err("Standalone conversion must create a new output.".into());
        }
        if source.format == format {
            return Err("Choose a different format to convert this file.".into());
        }
    }
    Ok(())
}

fn recheck(source: &Selected) -> Result<Vec<u8>, String> {
    let bytes = read_regular(&source.path)?;
    if fingerprint(&bytes) != source.fingerprint {
        return Err("The source changed after selection. Choose it again.".into());
    }
    Ok(bytes)
}

fn fingerprint(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

fn display_path(path: &Path) -> String {
    let value = path.to_string_lossy();
    if let Some(unc) = value.strip_prefix(r"\\?\UNC\") {
        return format!(r"\\{unc}");
    }
    value.strip_prefix(r"\\?\").unwrap_or(&value).to_string()
}

fn target_path(source: &Selected, format: Format) -> Result<PathBuf, String> {
    if source.format == format {
        return Err("Choose a different extension to replace the original.".into());
    }
    Ok(source.path.with_extension(format.extension()))
}

fn copy_name(source: &Selected, format: Format) -> Result<String, String> {
    let stem = source
        .path
        .file_stem()
        .ok_or("Invalid source filename.")?
        .to_string_lossy();
    let suffix = if source.format == format { "-copy" } else { "" };
    Ok(format!("{stem}{suffix}.{}", format.extension()))
}

fn copy_to(source: &Selected, path: &Path, format: Format) -> Result<(), String> {
    format.validate_path(path)?;
    let bytes = recheck(source)?;
    if path.exists() {
        return Err("The destination already exists. Choose a new filename.".into());
    }
    let parent = path.parent().ok_or("Choose an existing folder.")?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)
        .map_err(|e| format!("Could not create copy: {e}"))?;
    use std::io::Write;
    temp.write_all(&bytes)
        .and_then(|()| temp.as_file().sync_all())
        .map_err(|e| format!("Could not write copy: {e}"))?;
    temp.persist_noclobber(path)
        .map_err(|e| format!("Could not create copy without overwriting: {}", e.error))?;
    Ok(())
}

fn save_single(source: &Selected, path: &Path, format: Format, bytes: &[u8]) -> Result<(), String> {
    format.validate_path(path)?;
    drop(recheck(source)?);
    crate::document::write_new_atomic(path, bytes)
}

fn save_pages(source: &Selected, parent: &Path, pages: &[Vec<u8>]) -> Result<PathBuf, String> {
    if pages.len() < 2 || pages.len() > 999 || pages.iter().any(Vec::is_empty) {
        return Err("Invalid set of JPG pages.".into());
    }
    let stem = source
        .path
        .file_stem()
        .ok_or("Invalid source filename.")?
        .to_string_lossy();
    let target = parent.join(format!("{stem}-pages"));
    if target.exists() {
        return Err("The page folder already exists. Choose a different parent folder.".into());
    }
    let staging = tempfile::Builder::new()
        .prefix(".polyme-")
        .tempdir_in(parent)
        .map_err(|e| format!("Could not create temporary folder: {e}"))?;
    for (index, page) in pages.iter().enumerate() {
        crate::document::write_new_atomic(
            &staging.path().join(format!("page-{:03}.jpg", index + 1)),
            page,
        )?;
    }
    drop(recheck(source)?);
    if let Err(error) = rename_no_clobber(staging.path(), &target) {
        return Err(if target.exists() {
            "The page folder already exists. Choose a different parent folder.".into()
        } else {
            error
        });
    }
    Ok(target)
}

#[cfg(windows)]
fn rename_no_clobber(from: &Path, to: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    extern "system" {
        fn MoveFileW(existing: *const u16, new: *const u16) -> i32;
    }
    let from: Vec<u16> = from.as_os_str().encode_wide().chain(Some(0)).collect();
    let to: Vec<u16> = to.as_os_str().encode_wide().chain(Some(0)).collect();
    // MoveFileW fails when the destination exists.
    if unsafe { MoveFileW(from.as_ptr(), to.as_ptr()) } == 0 {
        return Err(format!(
            "Could not rename without overwriting: {}",
            std::io::Error::last_os_error()
        ));
    }
    Ok(())
}

#[cfg(not(windows))]
fn rename_no_clobber(_: &Path, _: &Path) -> Result<(), String> {
    Err("Safe replacement is available on Windows only.".into())
}

fn replace(source: &Selected, format: Format, confirmed: bool) -> Result<Option<PathBuf>, String> {
    let target = target_path(source, format)?;
    if !confirmed {
        return Ok(None);
    }
    drop(recheck(source)?);
    rename_no_clobber(&source.path, &target)?;
    Ok(Some(target))
}

#[tauri::command]
pub async fn pick_rebuild_source(app: AppHandle) -> Result<Option<SourceInfo>, String> {
    crate::blocking(move || {
        let Some(file) = app
            .dialog()
            .file()
            .add_filter("JPG, PDF or HTML", &["jpg", "jpeg", "pdf", "html", "htm"])
            .blocking_pick_file()
        else {
            return Ok(None);
        };
        let path = file.into_path().map_err(|e| e.to_string())?;
        let format = Format::from_path(&path)?;
        let bytes = read_regular(&path)?;
        let kind = classify(format, &bytes)?;
        let path = path
            .canonicalize()
            .map_err(|e| format!("Could not resolve source: {e}"))?;
        let name = path
            .file_name()
            .ok_or("Invalid source name.")?
            .to_string_lossy()
            .into_owned();
        let info = SourceInfo {
            name,
            bytes: bytes.len(),
            format,
            kind,
        };
        *app.state::<Rebuilder>()
            .0
            .lock()
            .map_err(|_| "Cannot change the format right now. Restart PolyMe and try again.")? =
            Some(Selected {
                path,
                fingerprint: fingerprint(&bytes),
                format,
                kind,
            });
        Ok(Some(info))
    })
    .await
}

#[tauri::command]
pub async fn rebuild_file(
    app: AppHandle,
    format: Format,
    action: Action,
) -> Result<Option<String>, String> {
    let source = app
        .state::<Rebuilder>()
        .0
        .lock()
        .map_err(|_| "Cannot change the format right now. Restart PolyMe and try again.")?
        .clone()
        .ok_or("Choose a file first.")?;
    validate_conversion(&source, format, action)?;
    if source.kind == Kind::Standalone {
        let checked = source.clone();
        let bytes = crate::blocking(move || recheck(&checked)).await?;
        let converted = if source.format == Format::Html {
            let pdf = crate::html_render::render_html_pdf(&app, &bytes).await?;
            if format == Format::Pdf {
                Converted::Single(pdf)
            } else {
                crate::blocking(move || {
                    crate::conversion::convert_without_html(Format::Pdf, format, &pdf)
                })
                .await?
            }
        } else {
            let input_format = source.format;
            crate::blocking(move || {
                crate::conversion::convert_without_html(input_format, format, &bytes)
            })
            .await?
        };
        return crate::blocking(move || {
            let path = match converted {
                Converted::Single(bytes) => {
                    let Some(file) = app
                        .dialog()
                        .file()
                        .add_filter("Converted file", &[format.extension()])
                        .set_file_name(copy_name(&source, format)?)
                        .blocking_save_file()
                    else {
                        return Ok(None);
                    };
                    let path = file.into_path().map_err(|e| e.to_string())?;
                    save_single(&source, &path, format, &bytes)?;
                    path
                }
                Converted::JpegPages(pages) => {
                    let Some(folder) = app
                        .dialog()
                        .file()
                        .set_title("Choose the parent folder for JPG pages")
                        .blocking_pick_folder()
                    else {
                        return Ok(None);
                    };
                    let parent = folder.into_path().map_err(|e| e.to_string())?;
                    save_pages(&source, &parent, &pages)?
                }
            };
            Ok(Some(display_path(&path)))
        })
        .await;
    }
    crate::blocking(move || {
        let result = match action {
            Action::Copy => {
                let name = copy_name(&source, format)?;
                let Some(file) = app
                    .dialog()
                    .file()
                    .add_filter("Export", &[format.extension()])
                    .set_file_name(name)
                    .blocking_save_file()
                else {
                    return Ok(None);
                };
                let path = file.into_path().map_err(|e| e.to_string())?;
                copy_to(&source, &path, format)?;
                Some(path)
            }
            Action::Replace => {
                let target = target_path(&source, format)?;
                let message = format!(
                    "Rename this file?\n{}\n\nTo:\n{}",
                    display_path(&source.path),
                    display_path(&target)
                );
                let confirmed = app
                    .dialog()
                    .message(message)
                    .title("Replace original")
                    .buttons(MessageDialogButtons::OkCancel)
                    .blocking_show();
                replace(&source, format, confirmed)?
            }
        };
        Ok(result.map(|path| display_path(&path)))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::{dictionary, Document, Object};

    fn combined() -> Vec<u8> {
        let mut pdf = Document::with_version("1.7");
        let pages = pdf.new_object_id();
        let page = pdf.add_object(dictionary! {
            "Type" => "Page", "Parent" => pages,
            "MediaBox" => vec![0.into(), 0.into(), 200.into(), 200.into()],
        });
        pdf.objects.insert(
            pages,
            Object::Dictionary(dictionary! {
                "Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1,
            }),
        );
        let catalog = pdf.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
        pdf.trailer.set("Root", catalog);
        let mut pdf_bytes = Vec::new();
        pdf.save_to(&mut pdf_bytes).unwrap();
        crate::export::prepare(
            &crate::feasibility::fixture_jpeg().unwrap(),
            &pdf_bytes,
            b"<!doctype html><p>Test</p>",
            Default::default(),
        )
        .unwrap()
        .bytes
    }

    fn selected(path: PathBuf, bytes: &[u8], format: Format) -> Selected {
        std::fs::write(&path, bytes).unwrap();
        Selected {
            path,
            fingerprint: fingerprint(bytes),
            format,
            kind: Kind::Combined,
        }
    }

    #[test]
    fn copy_names_preserve_stems_when_changing_format() {
        let source = Selected {
            path: PathBuf::from("report.v2.pdf"),
            fingerprint: [0; 32],
            format: Format::Pdf,
            kind: Kind::Combined,
        };
        assert_eq!(copy_name(&source, Format::Jpeg).unwrap(), "report.v2.jpg");
        assert_eq!(copy_name(&source, Format::Html).unwrap(), "report.v2.html");
        assert_eq!(
            copy_name(&source, Format::Pdf).unwrap(),
            "report.v2-copy.pdf"
        );
        assert_eq!(
            target_path(&source, Format::Jpeg).unwrap(),
            PathBuf::from("report.v2.jpg")
        );
        assert!(target_path(&source, Format::Pdf).is_err());
    }

    #[test]
    fn validates_combined_and_rejects_damaged_files() {
        let bytes = combined();
        validate(&bytes).unwrap();
        assert!(validate(b"ordinary file").is_err());
        assert!(validate(&bytes[..bytes.len() / 2]).is_err());
        let mut damaged = bytes.clone();
        damaged[0] = b'?';
        assert!(validate(&damaged).is_err());
    }

    #[test]
    fn classifies_standalone_and_rejects_mismatches_and_damaged_exports() {
        let jpeg = crate::feasibility::fixture_jpeg().unwrap();
        assert!(classify(Format::Jpeg, &jpeg) == Ok(Kind::Standalone));
        let mut padded = jpeg.clone();
        padded.extend_from_slice(b"\0\0metadata");
        assert!(classify(Format::Jpeg, &padded) == Ok(Kind::Standalone));
        let mut damaged_tail = jpeg.clone();
        damaged_tail.extend_from_slice(b"\n%PDF-1.7");
        assert!(classify(Format::Jpeg, &damaged_tail).is_err());
        assert!(classify(Format::Html, b"<!doctype html><p>Example</p>") == Ok(Kind::Standalone));
        assert!(classify(Format::Pdf, &jpeg).is_err());
        assert!(classify(Format::Html, &jpeg).is_err());
        assert!(classify(Format::Jpeg, b"not a JPEG").is_err());
        let bytes = combined();
        assert!(classify(Format::Html, &bytes) == Ok(Kind::Combined));
        assert!(classify(Format::Jpeg, &bytes[..bytes.len() / 2]).is_err());
        assert!(classify(Format::Html, b"<script>bad()</script>").is_err());
    }

    #[test]
    fn standalone_requires_a_different_format_and_new_output() {
        let source = Selected {
            path: PathBuf::from("example.jpg"),
            fingerprint: [0; 32],
            format: Format::Jpeg,
            kind: Kind::Standalone,
        };
        assert!(validate_conversion(&source, Format::Jpeg, Action::Copy).is_err());
        assert!(validate_conversion(&source, Format::Pdf, Action::Replace).is_err());
        assert!(validate_conversion(&source, Format::Pdf, Action::Copy).is_ok());
    }

    #[test]
    fn single_output_refuses_invalid_names_collisions_and_stale_sources() {
        let dir = tempfile::tempdir().unwrap();
        let mut source = selected(dir.path().join("original.jpg"), b"original", Format::Jpeg);
        source.kind = Kind::Standalone;
        let path = dir.path().join("result.pdf");
        assert!(save_single(&source, &dir.path().join("result.jpg"), Format::Pdf, b"pdf").is_err());
        save_single(&source, &path, Format::Pdf, b"pdf").unwrap();
        assert!(save_single(&source, &path, Format::Pdf, b"other").is_err());
        std::fs::write(&source.path, b"changed").unwrap();
        assert!(save_single(&source, &dir.path().join("other.pdf"), Format::Pdf, b"pdf").is_err());
        assert_eq!(std::fs::read(path).unwrap(), b"pdf");
    }

    #[cfg(windows)]
    #[test]
    fn page_folders_are_published_without_overwriting() {
        let dir = tempfile::tempdir().unwrap();
        let mut source = selected(dir.path().join("report.pdf"), b"original", Format::Pdf);
        source.kind = Kind::Standalone;
        let pages = vec![b"one".to_vec(), b"two".to_vec()];
        let target = save_pages(&source, dir.path(), &pages).unwrap();
        assert_eq!(target, dir.path().join("report-pages"));
        assert_eq!(std::fs::read(target.join("page-002.jpg")).unwrap(), b"two");
        assert!(save_pages(&source, dir.path(), &pages).is_err());
        std::fs::write(&source.path, b"changed").unwrap();
        let other = dir.path().join("other");
        std::fs::create_dir(&other).unwrap();
        assert!(save_pages(&source, &other, &pages).is_err());
        assert_eq!(std::fs::read_dir(&other).unwrap().count(), 0);
    }

    #[test]
    fn copies_preserve_bytes_and_refuse_collisions_or_stale_sources() {
        let dir = tempfile::tempdir().unwrap();
        let bytes = combined();
        let source = selected(dir.path().join("original.html"), &bytes, Format::Html);
        assert!(copy_to(&source, &source.path, Format::Html).is_err());
        for format in [Format::Jpeg, Format::Pdf, Format::Html] {
            let path = dir.path().join(format!("copy.{}", format.extension()));
            copy_to(&source, &path, format).unwrap();
            assert_eq!(std::fs::read(&path).unwrap(), bytes);
            assert!(copy_to(&source, &path, format).is_err());
        }
        std::fs::write(&source.path, b"changed").unwrap();
        assert!(copy_to(&source, &dir.path().join("stale.pdf"), Format::Pdf).is_err());
        assert_eq!(std::fs::read(&source.path).unwrap(), b"changed");
    }

    #[cfg(windows)]
    #[test]
    fn replacement_is_confirmed_and_never_clobbers() {
        let dir = tempfile::tempdir().unwrap();
        let bytes = combined();
        let source = selected(dir.path().join("original.html"), &bytes, Format::Html);
        assert!(replace(&source, Format::Html, true).is_err());
        assert!(replace(&source, Format::Pdf, false).unwrap().is_none());
        let target = dir.path().join("original.pdf");
        std::fs::write(&target, b"existing").unwrap();
        assert!(replace(&source, Format::Pdf, true).is_err());
        assert_eq!(std::fs::read(&target).unwrap(), b"existing");
        assert_eq!(std::fs::read(&source.path).unwrap(), bytes);
        std::fs::remove_file(&target).unwrap();
        assert_eq!(
            replace(&source, Format::Pdf, true).unwrap(),
            Some(target.clone())
        );
        assert_eq!(std::fs::read(target).unwrap(), bytes);
        assert!(!source.path.exists());
    }
}
