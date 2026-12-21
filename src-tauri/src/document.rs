use base64::{engine::general_purpose::STANDARD, Engine};
use image::{codecs::jpeg::JpegEncoder, DynamicImage, ImageDecoder, ImageFormat, ImageReader};
use serde::{Deserialize, Serialize};
use std::{io::Cursor, path::Path};

pub const MAX_JPEG: usize = 12 * 1024 * 1024;
pub const MAX_PROJECT: usize = 17 * 1024 * 1024;
const MAX_PIXELS: u64 = 12_000_000;

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum PdfViewer {
    Chrome,
    Firefox,
    Edge,
    Acrobat,
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum HtmlViewer {
    Chrome,
    Firefox,
    Edge,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fields {
    pub title: String,
    pub description: String,
    pub pdf_viewer: PdfViewer,
    pub html_viewer: HtmlViewer,
}

impl Default for Fields {
    fn default() -> Self {
        Self {
            title: "PolyMe Landscape".into(),
            description: "A synthetic landscape for offline viewer testing.".into(),
            pdf_viewer: PdfViewer::Chrome,
            html_viewer: HtmlViewer::Chrome,
        }
    }
}

impl Fields {
    pub fn validate(&self) -> Result<(), String> {
        if self.title.trim().is_empty() || self.title.chars().count() > 80 {
            return Err("Enter a title of 1–80 characters.".into());
        }
        if self.description.chars().count() > 1200 {
            return Err("The description must contain at most 1,200 characters.".into());
        }
        if self
            .title
            .chars()
            .chain(self.description.chars())
            .any(|c| c.is_control() && c != '\n' && c != '\r' && c != '\t')
        {
            return Err("Remove control characters from the document text.".into());
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Project {
    version: u32,
    fields: Fields,
    jpeg: String,
}

pub fn decode_jpeg(bytes: &[u8]) -> Result<DynamicImage, String> {
    if bytes.len() > MAX_JPEG || !bytes.starts_with(&[0xff, 0xd8]) {
        return Err("Choose a JPEG file smaller than 12 MB.".into());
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
        return Err("The normalized JPEG exceeds 12 MB. Resize the image and try again.".into());
    }
    Ok(bytes)
}

pub fn import_jpeg(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let jpeg = encode_jpeg(&decode_jpeg(bytes)?)?;
    validate_export_image(&jpeg)?;
    Ok(jpeg)
}

pub fn validate_export_image(jpeg: &[u8]) -> Result<(), String> {
    if jpeg.windows(3).any(|w| w == b"-->") || jpeg.windows(4).any(|w| w == b"--!>" || w == b"<!--")
    {
        return Err("This JPEG contains bytes incompatible with the HTML view. Re-export it as a new JPEG and import it again.".into());
    }
    Ok(())
}

pub fn preview(bytes: &[u8]) -> Result<String, String> {
    let image = decode_jpeg(bytes)?.thumbnail(960, 600);
    Ok(format!(
        "data:image/jpeg;base64,{}",
        STANDARD.encode(encode_jpeg(&image)?)
    ))
}

pub fn serialize(fields: Fields, jpeg: &[u8]) -> Result<Vec<u8>, String> {
    fields.validate()?;
    serde_json::to_vec(&Project {
        version: 1,
        fields,
        jpeg: STANDARD.encode(jpeg),
    })
    .map_err(|e| format!("Could not save project: {e}"))
}

pub fn deserialize(bytes: &[u8]) -> Result<(Fields, Vec<u8>), String> {
    if bytes.len() > MAX_PROJECT {
        return Err("Project exceeds the 17 MB limit.".into());
    }
    let project: Project =
        serde_json::from_slice(bytes).map_err(|e| format!("Invalid project: {e}"))?;
    if project.version != 1 {
        return Err(format!("Unsupported project version {}.", project.version));
    }
    project.fields.validate()?;
    let jpeg = STANDARD
        .decode(project.jpeg)
        .map_err(|e| format!("Invalid project image: {e}"))?;
    let orientation = {
        let reader = ImageReader::with_format(Cursor::new(&jpeg), ImageFormat::Jpeg);
        let mut decoder = reader
            .into_decoder()
            .map_err(|e| format!("Invalid project JPEG: {e}"))?;
        decoder
            .orientation()
            .map_err(|e| format!("Invalid JPEG orientation: {e}"))?
    };
    let jpeg = if orientation != image::metadata::Orientation::NoTransforms {
        import_jpeg(&jpeg)?
    } else {
        decode_jpeg(&jpeg)?;
        validate_export_image(&jpeg)?;
        jpeg
    };
    Ok((project.fields, jpeg))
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
            "File exceeds the {} MB limit.",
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

    #[test]
    fn project_round_trip_and_invalid_input() {
        let jpeg = crate::feasibility::fixture_jpeg().unwrap();
        let fields = Fields {
            title: "山 & <title>".into(),
            description: "A saved description".into(),
            pdf_viewer: PdfViewer::Acrobat,
            html_viewer: HtmlViewer::Firefox,
        };
        let bytes = serialize(fields.clone(), &jpeg).unwrap();
        let (restored, image) = deserialize(&bytes).unwrap();
        assert_eq!(restored.title, fields.title);
        assert_eq!(restored.description, fields.description);
        assert!(restored.pdf_viewer == PdfViewer::Acrobat);
        assert!(restored.html_viewer == HtmlViewer::Firefox);
        assert_eq!(image, jpeg);
        assert!(import_jpeg(b"not a jpeg").is_err());
        assert!(deserialize(b"{}").is_err());
        assert!(deserialize(&vec![0; MAX_PROJECT + 1]).is_err());
        let mut unsupported: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        unsupported["version"] = 2.into();
        assert!(deserialize(&serde_json::to_vec(&unsupported).unwrap())
            .err()
            .unwrap()
            .contains("Unsupported project version"));
    }

    #[test]
    fn rejects_oversized_jpeg_dimensions_before_decoding() {
        let mut jpeg = crate::feasibility::fixture_jpeg().unwrap();
        let sof = jpeg.windows(2).position(|w| w == [0xff, 0xc0]).unwrap();
        jpeg[sof + 5..sof + 9].copy_from_slice(&[0x20, 0x00, 0x20, 0x00]);
        assert!(decode_jpeg(&jpeg).unwrap_err().contains("Resize the JPEG"));
    }

    #[test]
    fn failed_write_preserves_existing_destination() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("existing");
        std::fs::write(&path, b"original").unwrap();
        assert!(write_atomic(&path.join("child"), b"new").is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"original");
        write_atomic(&path, b"replacement").unwrap();
        assert_eq!(std::fs::read(path).unwrap(), b"replacement");
    }
}
