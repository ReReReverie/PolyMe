use crate::export::ExportSettings;
use base64::{engine::general_purpose::STANDARD, Engine};
use image::{codecs::jpeg::JpegEncoder, DynamicImage, ImageDecoder, ImageFormat, ImageReader};
use serde::{Deserialize, Serialize};
use std::{io::Cursor, path::Path, sync::Arc};

pub const MAX_JPEG: usize = 12 * 1024 * 1024;
pub const MAX_PDF: usize = 25 * 1024 * 1024;
pub const MAX_HTML: usize = 8 * 1024 * 1024;
pub const MAX_PROJECT: usize = 61 * 1024 * 1024;
const MAX_PIXELS: u64 = 12_000_000;

#[derive(Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum PdfViewer {
    #[default]
    Chrome,
    Firefox,
    Edge,
    Acrobat,
}

#[derive(Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum HtmlViewer {
    #[default]
    Chrome,
    Firefox,
    Edge,
}

#[derive(Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Preferences {
    pub pdf_viewer: PdfViewer,
    pub html_viewer: HtmlViewer,
    #[serde(default)]
    pub settings: ExportSettings,
}

impl Preferences {
    pub fn validate(self) -> Result<(), String> {
        self.settings.validate()
    }
}

#[derive(Clone)]
pub struct Asset {
    pub name: String,
    pub bytes: Arc<[u8]>,
}

#[derive(Clone, Default)]
pub struct Assets {
    pub jpeg: Option<Asset>,
    pub pdf: Option<Asset>,
    pub html: Option<Asset>,
}

#[derive(Clone, Copy)]
pub enum Slot {
    Jpeg,
    Pdf,
    Html,
}

pub struct Complete<'a> {
    pub jpeg: &'a [u8],
    pub pdf: &'a [u8],
    pub html: &'a [u8],
}

impl Slot {
    pub fn limit(self) -> usize {
        match self {
            Self::Jpeg => MAX_JPEG,
            Self::Pdf => MAX_PDF,
            Self::Html => MAX_HTML,
        }
    }
}

impl Assets {
    pub fn replace(&mut self, slot: Slot, asset: Asset) {
        *match slot {
            Slot::Jpeg => &mut self.jpeg,
            Slot::Pdf => &mut self.pdf,
            Slot::Html => &mut self.html,
        } = Some(asset);
    }

    pub fn complete(&self) -> Result<Complete<'_>, String> {
        match (&self.jpeg, &self.pdf, &self.html) {
            (Some(jpeg), Some(pdf), Some(html)) => Ok(Complete {
                jpeg: &jpeg.bytes,
                pdf: &pdf.bytes,
                html: &html.bytes,
            }),
            _ => Err("Choose a JPEG, PDF and HTML file before exporting.".into()),
        }
    }
}

#[derive(Serialize)]
pub struct Snapshot {
    pub jpeg: Option<String>,
    pub pdf: Option<String>,
    pub html: Option<String>,
    pub preview: Option<String>,
    pub preferences: Preferences,
    pub sizes: SourceSizes,
    pub notice: Option<String>,
}

#[derive(Serialize)]
pub struct SourceSizes {
    pub jpeg: Option<usize>,
    pub pdf: Option<usize>,
    pub html: Option<usize>,
}

pub fn snapshot(
    assets: &Assets,
    preferences: Preferences,
    notice: Option<String>,
) -> Result<Snapshot, String> {
    Ok(Snapshot {
        jpeg: assets.jpeg.as_ref().map(|asset| asset.name.clone()),
        pdf: assets.pdf.as_ref().map(|asset| asset.name.clone()),
        html: assets.html.as_ref().map(|asset| asset.name.clone()),
        preview: assets
            .jpeg
            .as_ref()
            .map(|asset| preview(&asset.bytes))
            .transpose()?,
        preferences,
        sizes: SourceSizes {
            jpeg: assets.jpeg.as_ref().map(|asset| asset.bytes.len()),
            pdf: assets.pdf.as_ref().map(|asset| asset.bytes.len()),
            html: assets.html.as_ref().map(|asset| asset.bytes.len()),
        },
        notice,
    })
}

pub fn decode_jpeg(bytes: &[u8]) -> Result<DynamicImage, String> {
    if bytes.len() > MAX_JPEG || !bytes.starts_with(&[0xff, 0xd8]) {
        return Err("Choose a JPEG file no larger than 12 MiB.".into());
    }
    let reader = ImageReader::with_format(Cursor::new(bytes), ImageFormat::Jpeg);
    let mut decoder = reader
        .into_decoder()
        .map_err(|e| format!("Invalid JPEG: {e}"))?;
    let (width, height) = decoder.dimensions();
    if width == 0
        || height == 0
        || u64::from(width) * u64::from(height) > MAX_PIXELS
        || width > 8192
        || height > 8192
    {
        return Err("Resize the JPEG to at most 12 megapixels and 8,192 pixels per side.".into());
    }
    let orientation = decoder
        .orientation()
        .map_err(|e| format!("Invalid JPEG orientation: {e}"))?;
    let mut image =
        DynamicImage::from_decoder(decoder).map_err(|e| format!("Could not decode JPEG: {e}"))?;
    image.apply_orientation(orientation);
    Ok(image)
}

pub fn encode_jpeg(image: &DynamicImage) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    JpegEncoder::new_with_quality(&mut bytes, 85)
        .encode_image(image)
        .map_err(|e| format!("Could not encode JPEG: {e}"))?;
    if bytes.len() > MAX_JPEG {
        return Err("The normalized JPEG exceeds 12 MiB. Resize the image and try again.".into());
    }
    Ok(bytes)
}

pub fn validate_export_image(jpeg: &[u8]) -> Result<(), String> {
    if jpeg.windows(3).any(|w| w == b"-->") || jpeg.windows(4).any(|w| w == b"--!>" || w == b"<!--")
    {
        return Err("This JPEG contains bytes incompatible with the HTML view. Re-export it as a new JPEG and import it again.".into());
    }
    Ok(())
}

pub fn jpeg_end(bytes: &[u8]) -> Result<usize, String> {
    if !bytes.starts_with(&[0xff, 0xd8]) {
        return Err("Choose a valid JPEG file.".into());
    }
    // Walk JPEG segments and entropy-coded scans so embedded thumbnails cannot
    // be mistaken for the end of the main image.
    let mut position = 2;
    let mut in_scan = false;
    loop {
        if in_scan {
            while position < bytes.len() && bytes[position] != 0xff {
                position += 1;
            }
        }
        if bytes.get(position) != Some(&0xff) {
            return Err("JPEG is missing a valid end marker. Save a clean JPEG copy.".into());
        }
        while bytes.get(position) == Some(&0xff) {
            position += 1;
        }
        let marker = *bytes.get(position).ok_or("Incomplete JPEG marker.")?;
        position += 1;
        if in_scan && (marker == 0 || (0xd0..=0xd7).contains(&marker)) {
            continue;
        }
        in_scan = false;
        match marker {
            0xd9 => {
                return Ok(position);
            }
            0xd8 | 0x00 | 0xd0..=0xd7 => return Err("Invalid JPEG marker sequence.".into()),
            0x01 => continue,
            _ => {
                let length = bytes
                    .get(position..position + 2)
                    .ok_or("Incomplete JPEG segment.")?;
                let length = usize::from(u16::from_be_bytes([length[0], length[1]]));
                if length < 2 || position + length > bytes.len() {
                    return Err("Invalid JPEG segment length.".into());
                }
                position += length;
                in_scan = marker == 0xda;
            }
        }
    }
}

pub fn import_jpeg(bytes: &[u8]) -> Result<Vec<u8>, String> {
    if bytes.len() > MAX_JPEG {
        return Err("Choose a JPEG file no larger than 12 MiB.".into());
    }
    let jpeg = &bytes[..jpeg_end(bytes)?];
    decode_jpeg(jpeg)?;
    validate_export_image(jpeg)?;
    Ok(jpeg.to_vec())
}

fn preview(bytes: &[u8]) -> Result<String, String> {
    let image = decode_jpeg(bytes)?.thumbnail(960, 600);
    Ok(format!(
        "data:image/jpeg;base64,{}",
        STANDARD.encode(encode_jpeg(&image)?)
    ))
}

fn validate_name(name: &str) -> Result<(), String> {
    if name.is_empty()
        || name.chars().count() > 255
        || name
            .chars()
            .any(|c| c.is_control() || c == '/' || c == '\\' || c == ':')
    {
        return Err("The asset filename is invalid.".into());
    }
    Ok(())
}

pub fn import_asset(slot: Slot, name: String, bytes: &[u8]) -> Result<Asset, String> {
    validate_name(&name)?;
    if bytes.len() > slot.limit() {
        return Err(format!(
            "File exceeds the {} MiB limit.",
            slot.limit() / (1024 * 1024)
        ));
    }
    let bytes = match slot {
        Slot::Jpeg => import_jpeg(bytes)?,
        Slot::Pdf => {
            crate::export::validate_pdf(bytes)?;
            bytes.to_vec()
        }
        Slot::Html => {
            crate::export::validate_html(bytes)?;
            bytes.to_vec()
        }
    };
    Ok(Asset {
        name,
        bytes: bytes.into(),
    })
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredAsset {
    name: String,
    data: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Project {
    version: u32,
    preferences: Preferences,
    jpeg: Option<StoredAsset>,
    pdf: Option<StoredAsset>,
    html: Option<StoredAsset>,
}

#[derive(Deserialize)]
struct Version {
    version: u32,
}

#[derive(Deserialize)]
struct LegacyFields {
    pdf_viewer: PdfViewer,
    html_viewer: HtmlViewer,
}

#[derive(Deserialize)]
struct LegacyProject {
    fields: LegacyFields,
    jpeg: String,
}

fn store(asset: &Option<Asset>) -> Option<StoredAsset> {
    asset.as_ref().map(|asset| StoredAsset {
        name: asset.name.clone(),
        data: STANDARD.encode(&asset.bytes),
    })
}

pub fn serialize(assets: &Assets, preferences: Preferences) -> Result<Vec<u8>, String> {
    preferences.validate()?;
    let project = Project {
        version: 2,
        preferences,
        jpeg: store(&assets.jpeg),
        pdf: store(&assets.pdf),
        html: store(&assets.html),
    };
    let bytes = serde_json::to_vec(&project).map_err(|e| format!("Could not save project: {e}"))?;
    if bytes.len() > MAX_PROJECT {
        return Err("Project exceeds the 61 MiB limit.".into());
    }
    Ok(bytes)
}

fn restore(slot: Slot, stored: Option<StoredAsset>) -> Result<Option<Asset>, String> {
    let Some(stored) = stored else {
        return Ok(None);
    };
    validate_name(&stored.name)?;
    if stored.data.len() > slot.limit().div_ceil(3) * 4 {
        return Err("Embedded asset exceeds its size limit.".into());
    }
    let bytes = STANDARD
        .decode(stored.data)
        .map_err(|e| format!("Invalid embedded asset: {e}"))?;
    if bytes.len() > slot.limit() {
        return Err("Embedded asset exceeds its size limit.".into());
    }
    match slot {
        Slot::Jpeg => return import_asset(slot, stored.name, &bytes).map(Some),
        Slot::Pdf => crate::export::validate_pdf(&bytes)?,
        Slot::Html => crate::export::validate_html(&bytes)?,
    }
    Ok(Some(Asset {
        name: stored.name,
        bytes: bytes.into(),
    }))
}

pub struct Restored {
    pub assets: Assets,
    pub preferences: Preferences,
    pub legacy: bool,
}

pub fn deserialize(bytes: &[u8]) -> Result<Restored, String> {
    if bytes.len() > MAX_PROJECT {
        return Err("Project exceeds the 61 MiB limit.".into());
    }
    let version: Version =
        serde_json::from_slice(bytes).map_err(|e| format!("Invalid project: {e}"))?;
    match version.version {
        1 => {
            let project: LegacyProject = serde_json::from_slice(bytes)
                .map_err(|e| format!("Invalid legacy project: {e}"))?;
            if project.jpeg.len() > MAX_JPEG.div_ceil(3) * 4 {
                return Err("Legacy JPEG exceeds the 12 MiB limit.".into());
            }
            let jpeg = STANDARD
                .decode(project.jpeg)
                .map_err(|e| format!("Invalid legacy JPEG: {e}"))?;
            let mut assets = Assets::default();
            assets.replace(
                Slot::Jpeg,
                import_asset(Slot::Jpeg, "Recovered image.jpg".into(), &jpeg)?,
            );
            Ok(Restored {
                assets,
                preferences: Preferences {
                    pdf_viewer: project.fields.pdf_viewer,
                    html_viewer: project.fields.html_viewer,
                    ..Preferences::default()
                },
                legacy: true,
            })
        }
        2 => {
            let project: Project =
                serde_json::from_slice(bytes).map_err(|e| format!("Invalid project: {e}"))?;
            project.preferences.validate()?;
            Ok(Restored {
                assets: Assets {
                    jpeg: restore(Slot::Jpeg, project.jpeg)?,
                    pdf: restore(Slot::Pdf, project.pdf)?,
                    html: restore(Slot::Html, project.html)?,
                },
                preferences: project.preferences,
                legacy: false,
            })
        }
        version => Err(format!("Unsupported project version {version}.")),
    }
}

pub fn read_limited(path: &Path, limit: usize) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let file = std::fs::File::open(path).map_err(|e| format!("Could not open file: {e}"))?;
    let mut bytes = Vec::new();
    file.take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("Could not read file: {e}"))?;
    if bytes.len() > limit {
        return Err(format!(
            "File exceeds the {} MiB limit.",
            limit / (1024 * 1024)
        ));
    }
    Ok(bytes)
}

pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or("Choose a file in an existing folder.")?;
    let mut temporary = tempfile::NamedTempFile::new_in(parent)
        .map_err(|e| format!("Could not create temporary file: {e}"))?;
    use std::io::Write;
    temporary
        .write_all(bytes)
        .and_then(|()| temporary.as_file().sync_all())
        .map_err(|e| format!("Could not write temporary file: {e}"))?;
    temporary
        .persist(path)
        .map_err(|e| format!("Could not replace destination: {}", e.error))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fmt::Write as _;

    fn static_pdf() -> Vec<u8> {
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
    fn partial_and_complete_projects_round_trip() {
        let preferences = Preferences {
            pdf_viewer: PdfViewer::Acrobat,
            html_viewer: HtmlViewer::Firefox,
            settings: ExportSettings {
                mode: crate::export::ExportMode::Optimize,
                ..ExportSettings::default()
            },
        };
        let mut assets = Assets::default();
        assets.replace(
            Slot::Html,
            import_asset(
                Slot::Html,
                "page.html".into(),
                b"<!doctype html><p>Portfolio</p>",
            )
            .unwrap(),
        );
        let partial = deserialize(&serialize(&assets, preferences).unwrap()).unwrap();
        assert!(partial.assets.jpeg.is_none() && partial.assets.pdf.is_none());
        assert!(partial.assets.html.is_some());
        assert!(partial.preferences == preferences);
        assert!(partial.assets.complete().is_err());

        let jpeg = crate::feasibility::fixture_jpeg().unwrap();
        assets.replace(
            Slot::Jpeg,
            import_asset(Slot::Jpeg, "photo.jpg".into(), &jpeg).unwrap(),
        );
        let pdf = static_pdf();
        assets.replace(
            Slot::Pdf,
            import_asset(Slot::Pdf, "paper.pdf".into(), &pdf).unwrap(),
        );
        let restored = deserialize(&serialize(&assets, preferences).unwrap()).unwrap();
        let complete = restored.assets.complete().unwrap();
        assert_eq!(complete.jpeg, assets.jpeg.as_ref().unwrap().bytes.as_ref());
        assert_eq!(complete.pdf, pdf);
        assert_eq!(complete.html, b"<!doctype html><p>Portfolio</p>");
        assert!(restored.preferences == preferences);
    }

    #[test]
    fn invalid_replacement_preserves_other_assets() {
        let mut assets = Assets::default();
        assets.replace(
            Slot::Html,
            import_asset(Slot::Html, "first.html".into(), b"<p>First</p>").unwrap(),
        );
        assert!(import_asset(Slot::Html, "bad.html".into(), b"<script>alert(1)</script>").is_err());
        assert!(import_asset(Slot::Pdf, "bad.pdf".into(), b"not a PDF").is_err());
        assert!(import_asset(Slot::Html, "large.html".into(), &vec![0; MAX_HTML + 1]).is_err());
        assert_eq!(assets.html.unwrap().name, "first.html");
        assert!(assets.pdf.is_none());
    }

    #[test]
    fn legacy_recovery_and_invalid_versions() {
        let jpeg = crate::feasibility::fixture_jpeg().unwrap();
        let legacy = serde_json::json!({
            "version": 1,
            "fields": { "title": "Old", "description": "Text", "pdf_viewer": "edge", "html_viewer": "firefox" },
            "jpeg": STANDARD.encode(jpeg),
        });
        let recovered = deserialize(&serde_json::to_vec(&legacy).unwrap()).unwrap();
        assert!(recovered.legacy && recovered.assets.jpeg.is_some());
        assert!(recovered.preferences.pdf_viewer == PdfViewer::Edge);
        assert!(recovered.preferences.html_viewer == HtmlViewer::Firefox);
        assert!(deserialize(br#"{"version":99}"#).is_err());
        assert!(deserialize(&vec![0; MAX_PROJECT + 1]).is_err());
    }

    #[test]
    fn preserves_jpeg_bytes_and_discards_trailing_data() {
        let jpeg = crate::feasibility::fixture_jpeg().unwrap();
        let mut source = jpeg.clone();
        source.extend_from_slice(b"unrelated trailing data");
        assert_eq!(import_jpeg(&source).unwrap(), jpeg);

        // An embedded marker in a length-delimited segment is not the image end.
        let mut with_metadata = vec![0xff, 0xd8, 0xff, 0xe1, 0, 6, 0xff, 0xd9, 1, 2];
        with_metadata.extend_from_slice(&jpeg[2..]);
        assert_eq!(import_jpeg(&with_metadata).unwrap(), with_metadata);
        assert!(import_jpeg(&jpeg[..jpeg.len() - 2]).is_err());
    }

    #[test]
    fn settings_round_trip_and_older_projects_default() {
        use crate::export::ExportMode;
        let settings = ExportSettings {
            mode: ExportMode::Custom,
            quality: 61,
            max_edge: 1200,
            compress_pdf: false,
        };
        let preferences = Preferences {
            settings,
            ..Preferences::default()
        };
        let mut assets = Assets::default();
        let jpeg = crate::feasibility::fixture_jpeg().unwrap();
        assets.replace(
            Slot::Jpeg,
            import_asset(Slot::Jpeg, "photo.jpg".into(), &jpeg).unwrap(),
        );
        let bytes = serialize(&assets, preferences).unwrap();
        let restored = deserialize(&bytes).unwrap();
        assert!(restored.preferences.settings == settings);
        let sizes = snapshot(&restored.assets, restored.preferences, None)
            .unwrap()
            .sizes;
        assert_eq!(sizes.jpeg, Some(jpeg.len()));
        assert_eq!(sizes.pdf, None);

        let mut old: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        old["preferences"]
            .as_object_mut()
            .unwrap()
            .remove("settings");
        let restored = deserialize(&serde_json::to_vec(&old).unwrap()).unwrap();
        assert!(restored.preferences.settings == ExportSettings::default());
        let invalid = Preferences {
            settings: ExportSettings {
                quality: 0,
                ..settings
            },
            ..preferences
        };
        assert!(serialize(&assets, invalid).is_err());
    }

    #[test]
    fn replacing_each_asset_preserves_the_other_two() {
        let jpeg = crate::feasibility::fixture_jpeg().unwrap();
        let pdf = static_pdf();
        let html = b"<!doctype html><p>Original</p>";
        let mut assets = Assets::default();
        assets.replace(
            Slot::Jpeg,
            import_asset(Slot::Jpeg, "photo.jpg".into(), &jpeg).unwrap(),
        );
        assets.replace(
            Slot::Pdf,
            import_asset(Slot::Pdf, "paper.pdf".into(), &pdf).unwrap(),
        );
        assets.replace(
            Slot::Html,
            import_asset(Slot::Html, "page.html".into(), html).unwrap(),
        );
        let original = assets.clone();

        let rotated = decode_jpeg(&jpeg).unwrap().rotate180();
        let replacement = encode_jpeg(&rotated).unwrap();
        assets.replace(
            Slot::Jpeg,
            import_asset(Slot::Jpeg, "new.jpg".into(), &replacement).unwrap(),
        );
        assert_eq!(
            assets.pdf.as_ref().unwrap().bytes,
            original.pdf.as_ref().unwrap().bytes
        );
        assert_eq!(
            assets.html.as_ref().unwrap().bytes,
            original.html.as_ref().unwrap().bytes
        );
        let new_jpeg = assets.jpeg.as_ref().unwrap().bytes.clone();

        let mut replacement_pdf = pdf.clone();
        replacement_pdf.extend_from_slice(b"\n");
        assets.replace(
            Slot::Pdf,
            import_asset(Slot::Pdf, "new.pdf".into(), &replacement_pdf).unwrap(),
        );
        assert_eq!(assets.jpeg.as_ref().unwrap().bytes, new_jpeg);
        assert_eq!(
            assets.html.as_ref().unwrap().bytes,
            original.html.as_ref().unwrap().bytes
        );
        let new_pdf = assets.pdf.as_ref().unwrap().bytes.clone();

        assets.replace(
            Slot::Html,
            import_asset(Slot::Html, "new.html".into(), b"<p>New</p>").unwrap(),
        );
        assert_eq!(assets.jpeg.as_ref().unwrap().bytes, new_jpeg);
        assert_eq!(assets.pdf.as_ref().unwrap().bytes, new_pdf);
    }

    #[test]
    fn oversized_dimensions_are_rejected_before_decode() {
        let mut jpeg = crate::feasibility::fixture_jpeg().unwrap();
        let sof = jpeg.windows(2).position(|w| w == [0xff, 0xc0]).unwrap();
        jpeg[sof + 5..sof + 9].copy_from_slice(&[0x20, 0x00, 0x20, 0x00]);
        assert!(decode_jpeg(&jpeg).unwrap_err().contains("Resize the JPEG"));
    }

    #[test]
    fn atomic_write_overwrites_and_preserves_on_failure() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("existing");
        std::fs::write(&path, b"original").unwrap();
        assert!(write_atomic(&path.join("child"), b"new").is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"original");
        write_atomic(&path, b"replacement").unwrap();
        assert_eq!(std::fs::read(path).unwrap(), b"replacement");
    }
}
