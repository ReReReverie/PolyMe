use std::{
    collections::HashMap,
    io::{Cursor, Read},
};

use base64::{engine::general_purpose::STANDARD, Engine};
use image::{ImageFormat, ImageReader};
use percent_encoding::percent_decode_str;
use zip::{CompressionMethod, ZipArchive};

pub(crate) const MAX_ZIP_BYTES: usize = 16 * 1024 * 1024;
const MAX_EXPANDED_BYTES: usize = 32 * 1024 * 1024;
const MAX_ENTRIES: usize = 256;

pub(crate) struct Bundle {
    files: HashMap<String, Vec<u8>>,
}

fn valid_component(part: &str) -> bool {
    !part.is_empty()
        && part != "."
        && part != ".."
        && !part
            .chars()
            .any(|c| c.is_control() || "\\:/<>|\"?*".contains(c))
}

fn image_mime(bytes: &[u8]) -> Option<&'static str> {
    let (format, mime) = if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        (ImageFormat::Jpeg, "image/jpeg")
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        (ImageFormat::Png, "image/png")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        (ImageFormat::Gif, "image/gif")
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        (ImageFormat::WebP, "image/webp")
    } else {
        return None;
    };
    let (width, height) = ImageReader::with_format(Cursor::new(bytes), format)
        .into_dimensions()
        .ok()?;
    (width > 0 && height > 0).then_some(mime)
}

fn reference_context(reference: &str) -> String {
    let mut chars = reference.chars();
    let prefix: String = chars.by_ref().take(120).collect();
    if chars.next().is_some() {
        format!("{prefix}…")
    } else {
        prefix
    }
}

impl Bundle {
    pub(crate) fn from_zip(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > MAX_ZIP_BYTES {
            return Err("ZIP exceeds the 16 MiB limit.".into());
        }
        let mut archive =
            ZipArchive::new(Cursor::new(bytes)).map_err(|e| format!("Invalid ZIP: {e}"))?;
        if archive.len() > MAX_ENTRIES || archive.has_duplicate_names() {
            return Err("ZIP contains too many entries or duplicate names.".into());
        }
        archive
            .validate_header_consistency()
            .map_err(|e| format!("Inconsistent ZIP headers: {e}"))?;
        let mut files = HashMap::new();
        let mut names = std::collections::HashSet::new();
        let mut total = 0usize;
        for index in 0..archive.len() {
            let mut entry = archive
                .by_index(index)
                .map_err(|e| format!("Cannot read ZIP entry {index}: {e}"))?;
            let name = std::str::from_utf8(entry.name_raw())
                .map_err(|_| "ZIP entry names must be UTF-8.")?
                .to_owned();
            let path = if entry.is_dir() {
                name.strip_suffix('/').unwrap_or(&name)
            } else {
                &name
            };
            if !path.split('/').all(valid_component) || !names.insert(path.to_lowercase()) {
                return Err(format!("Unsafe or duplicate ZIP path: {name}"));
            }
            let kind = entry.unix_mode().unwrap_or(0) & 0o170000;
            if entry.encrypted()
                || entry.is_symlink()
                || (kind != 0 && kind != 0o100000 && kind != 0o040000)
                || !matches!(
                    entry.compression(),
                    CompressionMethod::Stored | CompressionMethod::Deflated
                )
            {
                return Err(format!("Unsupported ZIP entry: {name}"));
            }
            let remaining = MAX_EXPANDED_BYTES - total;
            if entry.size() > remaining as u64 {
                return Err(format!("ZIP expanded size exceeds 32 MiB at {name}."));
            }
            let mut data = Vec::new();
            (&mut entry)
                .take(remaining as u64 + 1)
                .read_to_end(&mut data)
                .map_err(|e| format!("Cannot decompress {name}: {e}"))?;
            if data.len() > remaining || data.len() as u64 != entry.size() {
                return Err(format!("Invalid expanded size for {name}."));
            }
            total += data.len();
            if entry.is_dir() {
                if !data.is_empty() {
                    return Err(format!("Directory contains data: {name}"));
                }
            } else {
                files.insert(name, data);
            }
        }
        if !files.contains_key("index.html") {
            let candidates: Vec<_> = files
                .keys()
                .filter(|name| name.ends_with("/index.html"))
                .collect();
            if candidates.len() != 1 || candidates[0].matches('/').count() != 1 {
                return Err(
                    "ZIP needs index.html at its root or inside one enclosing folder.".into(),
                );
            }
            let prefix = candidates[0].strip_suffix("index.html").unwrap().to_owned();
            if files.keys().any(|name| !name.starts_with(&prefix)) {
                return Err("ZIP files must be inside the folder containing index.html.".into());
            }
            files = files
                .into_iter()
                .map(|(name, data)| (name[prefix.len()..].to_owned(), data))
                .collect();
        }
        Ok(Self { files })
    }

    pub(crate) fn entry_path(&self) -> &str {
        "index.html"
    }

    pub(crate) fn file(&self, path: &str) -> Result<&[u8], String> {
        self.files
            .get(path)
            .map(Vec::as_slice)
            .ok_or_else(|| format!("Missing ZIP file: {path}"))
    }

    pub(crate) fn resolve(&self, source_path: &str, reference: &str) -> Result<String, String> {
        let reference = reference.trim();
        if reference.len() > 4096 {
            return Err(format!("Reference is too long in {source_path}."));
        }
        let raw = reference.split(['?', '#']).next().unwrap_or("");
        if raw.is_empty() || raw.starts_with("//") || raw.contains('\\') {
            return Err(format!(
                "Unsupported reference in {source_path}: {reference}"
            ));
        }
        let raw_bytes = raw.as_bytes();
        for (i, byte) in raw_bytes.iter().enumerate() {
            if *byte == b'%'
                && (i + 2 >= raw_bytes.len()
                    || !raw_bytes[i + 1].is_ascii_hexdigit()
                    || !raw_bytes[i + 2].is_ascii_hexdigit())
            {
                return Err(format!("Invalid URL escape in {source_path}: {reference}"));
            }
        }
        let decoded = percent_decode_str(raw)
            .decode_utf8()
            .map_err(|_| format!("Invalid UTF-8 reference in {source_path}: {reference}"))?;
        if decoded.starts_with("//") || decoded.contains('\\') {
            return Err(format!(
                "Unsupported reference in {source_path}: {reference}"
            ));
        }
        let mut parts: Vec<&str> = if decoded.starts_with('/') {
            Vec::new()
        } else {
            if !source_path.split('/').all(valid_component) {
                return Err(format!("Invalid source path: {source_path}"));
            }
            source_path
                .split('/')
                .take(source_path.split('/').count() - 1)
                .collect()
        };
        for part in decoded.trim_start_matches('/').split('/') {
            match part {
                "." => {}
                ".." => {
                    if parts.pop().is_none() {
                        return Err(format!(
                            "Reference escapes website root in {source_path}: {reference}"
                        ));
                    }
                }
                p if valid_component(p) => parts.push(p),
                _ => {
                    return Err(format!(
                        "Unsupported reference in {source_path}: {reference}"
                    ))
                }
            }
        }
        let path = parts.join("/");
        self.file(&path)
            .map_err(|_| format!("Missing ZIP resource in {source_path}: {reference} ({path})"))?;
        Ok(path)
    }

    pub(crate) fn image_url(&self, source_path: &str, reference: &str) -> Result<String, String> {
        let reference = reference.trim();
        if reference
            .get(..5)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("data:"))
        {
            let invalid = || format!("Invalid or unsupported image data URL in {source_path}.");
            let (header, encoded) = reference.split_once(',').ok_or_else(invalid)?;
            if header.len() > 32 {
                return Err(invalid());
            }
            let mime = match header.to_ascii_lowercase().as_str() {
                "data:image/jpeg;base64" => "image/jpeg",
                "data:image/png;base64" => "image/png",
                "data:image/gif;base64" => "image/gif",
                "data:image/webp;base64" => "image/webp",
                _ => return Err(invalid()),
            };
            if encoded.len() > MAX_EXPANDED_BYTES.div_ceil(3) * 4 {
                return Err(format!("Image data URL exceeds 32 MiB in {source_path}."));
            }
            let bytes = STANDARD.decode(encoded).map_err(|_| invalid())?;
            if bytes.len() > MAX_EXPANDED_BYTES || image_mime(&bytes) != Some(mime) {
                return Err(invalid());
            }
            return Ok(format!("data:{mime};base64,{encoded}"));
        }
        let path = self.resolve(source_path, reference)?;
        let bytes = self.file(&path)?;
        let mime = image_mime(bytes).ok_or_else(|| {
            format!(
                "Invalid or unsupported image in {source_path}: {}",
                reference_context(&path)
            )
        })?;
        Ok(format!("data:{mime};base64,{}", STANDARD.encode(bytes)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::{write::SimpleFileOptions, ZipWriter};

    fn zip_files(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, bytes) in files {
            writer
                .start_file(
                    *name,
                    SimpleFileOptions::default().compression_method(CompressionMethod::Deflated),
                )
                .unwrap();
            writer.write_all(bytes).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    fn image_bytes(format: ImageFormat) -> Vec<u8> {
        let image = image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
            2,
            2,
            image::Rgb([120, 80, 200]),
        ));
        let mut output = Cursor::new(Vec::new());
        image.write_to(&mut output, format).unwrap();
        output.into_inner()
    }

    #[test]
    fn roots_and_resolution() {
        let png = image_bytes(ImageFormat::Png);
        let bytes = zip_files(&[
            ("site/index.html", b"page"),
            ("site/css/main.css", b"style"),
            ("site/img/caf\u{e9}.png", &png),
        ]);
        let bundle = Bundle::from_zip(&bytes).unwrap();
        assert_eq!(bundle.entry_path(), "index.html");
        assert_eq!(
            bundle
                .resolve("css/main.css", "../img/caf%C3%A9.png?v=2#x")
                .unwrap(),
            "img/café.png"
        );
        assert!(bundle
            .image_url("css/main.css", "/img/caf%C3%A9.png")
            .unwrap()
            .starts_with("data:image/png;base64,"));
        for reference in [
            "../../secret",
            "%2e%2e/%2e%2e/secret",
            "//host/image",
            "https://host/image",
            "file:x",
            "a\\b",
            "%FF",
            "%x1",
            "missing",
        ] {
            assert!(
                bundle.resolve("css/main.css", reference).is_err(),
                "{reference}"
            );
        }
        let root = zip_files(&[("index.html", b"root"), ("nested/index.html", b"other")]);
        assert_eq!(
            Bundle::from_zip(&root).unwrap().file("index.html").unwrap(),
            b"root"
        );
    }

    #[test]
    fn rejects_invalid_archives() {
        for files in [
            vec![("no.html", b"x".as_slice())],
            vec![
                ("a/index.html", b"x".as_slice()),
                ("b/index.html", b"x".as_slice()),
            ],
            vec![("a/b/index.html", b"x".as_slice())],
            vec![("index.html", b"x".as_slice()), ("../bad", b"x".as_slice())],
            vec![("index.html", b"x".as_slice()), ("/bad", b"x".as_slice())],
            vec![("index.html", b"x".as_slice()), ("a\\bad", b"x".as_slice())],
            vec![
                ("index.html", b"x".as_slice()),
                ("INDEX.HTML", b"x".as_slice()),
            ],
        ] {
            assert!(Bundle::from_zip(&zip_files(&files)).is_err());
        }
        assert!(Bundle::from_zip(b"not a zip").is_err());
        assert!(Bundle::from_zip(&vec![0; MAX_ZIP_BYTES + 1]).is_err());
        let large = vec![0; MAX_EXPANDED_BYTES + 1];
        assert!(Bundle::from_zip(&zip_files(&[("index.html", &large)])).is_err());
        let names: Vec<_> = (0..MAX_ENTRIES).map(|n| format!("file{n}")).collect();
        let mut files: Vec<_> = names
            .iter()
            .map(|name| (name.as_str(), b"".as_slice()))
            .collect();
        files.push(("index.html", b""));
        assert!(Bundle::from_zip(&zip_files(&files)).is_err());
    }

    #[test]
    fn image_types_are_detected_from_bytes() {
        let jpeg = image_bytes(ImageFormat::Jpeg);
        let png = image_bytes(ImageFormat::Png);
        let gif = image_bytes(ImageFormat::Gif);
        let webp = image_bytes(ImageFormat::WebP);
        let bundle = Bundle::from_zip(&zip_files(&[
            ("index.html", b"page"),
            ("jpeg", &jpeg),
            ("png", &png),
            ("gif", &gif),
            ("webp", &webp),
            ("fake.png", b"<svg/>"),
            ("truncated.png", b"\x89PNG\r\n\x1a\n"),
        ]))
        .unwrap();
        for (path, mime) in [
            ("jpeg", "image/jpeg"),
            ("png", "image/png"),
            ("gif", "image/gif"),
            ("webp", "image/webp"),
        ] {
            assert!(bundle
                .image_url("index.html", path)
                .unwrap()
                .starts_with(&format!("data:{mime};base64,")));
        }
        assert!(bundle.image_url("index.html", "fake.png").is_err());
        assert!(bundle.image_url("index.html", "truncated.png").is_err());
        let inline = format!("data:image/png;base64,{}", STANDARD.encode(&png));
        assert_eq!(bundle.image_url("index.html", &inline).unwrap(), inline);
        let mismatch = format!("data:image/jpeg;base64,{}", STANDARD.encode(&png));
        assert!(bundle.image_url("index.html", &mismatch).is_err());
        let invalid = format!("data:image/png;base64,{}", "!".repeat(100_000));
        assert!(bundle.image_url("index.html", &invalid).unwrap_err().len() < 200);
        assert!(bundle.resolve("index.html", &invalid).unwrap_err().len() < 200);
    }
}
