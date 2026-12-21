use crate::document::{decode_jpeg, validate_export_image};
use base64::{engine::general_purpose::STANDARD, Engine};
use image::{codecs::jpeg::JpegEncoder, imageops::FilterType};
use lopdf::{xref::XrefType, Document, Object};
use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};

const MAX_PDF: usize = 25 * 1024 * 1024;
const MAX_HTML: usize = 8 * 1024 * 1024;
const MAX_PAGES: usize = 200;

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum ExportMode {
    #[default]
    Preserve,
    Optimize,
    Custom,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, Eq, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct ExportSettings {
    pub mode: ExportMode,
    pub quality: u8,
    pub max_edge: u32,
    pub compress_pdf: bool,
}

impl Default for ExportSettings {
    fn default() -> Self {
        Self {
            mode: ExportMode::Preserve,
            quality: 85,
            max_edge: 0,
            compress_pdf: true,
        }
    }
}

impl ExportSettings {
    pub fn validate(self) -> Result<(), String> {
        if !(1..=100).contains(&self.quality) || self.max_edge > 8192 {
            return Err("JPEG quality must be 1–100 and maximum edge must be 0–8192.".into());
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct SizeEstimate {
    pub total_bytes: usize,
    pub jpeg_bytes: usize,
    pub pdf_bytes: usize,
    pub html_bytes: usize,
    pub overhead_bytes: usize,
}

pub struct PreparedExport {
    pub bytes: Vec<u8>,
    pub estimate: SizeEstimate,
}

fn inspect_object(object: &Object, depth: usize) -> Result<(), String> {
    if depth > 64 {
        return Err("PDF objects are nested too deeply. Simplify the PDF and try again.".into());
    }
    match object {
        Object::Dictionary(dict) => {
            for (key, value) in dict.iter() {
                if matches!(
                    key.as_slice(),
                    b"JavaScript"
                        | b"JS"
                        | b"OpenAction"
                        | b"AA"
                        | b"Launch"
                        | b"EmbeddedFiles"
                        | b"XFA"
                        | b"RichMedia"
                        | b"AcroForm"
                        | b"URI"
                        | b"SubmitForm"
                        | b"GoToR"
                ) {
                    return Err("PDF contains active content, forms, or external links. Export a static PDF and try again.".into());
                }
                if key == b"S"
                    && matches!(value, Object::Name(name) if matches!(name.as_slice(), b"JavaScript" | b"Launch" | b"GoToR" | b"URI" | b"SubmitForm" | b"ImportData"))
                {
                    return Err(
                        "PDF contains an active action. Export a static PDF and try again.".into(),
                    );
                }
                inspect_object(value, depth + 1)?;
            }
        }
        Object::Stream(stream) => {
            inspect_object(&Object::Dictionary(stream.dict.clone()), depth + 1)?
        }
        Object::Array(items) => {
            for item in items {
                inspect_object(item, depth + 1)?;
            }
        }
        _ => {}
    }
    Ok(())
}

fn disable_web_links(object: &mut Object) {
    match object {
        Object::Dictionary(dict) => {
            if matches!(dict.get(b"S"), Ok(Object::Name(name)) if name == b"URI") {
                *dict = lopdf::Dictionary::new();
                return;
            }
            for (_, value) in dict.iter_mut() {
                disable_web_links(value);
            }
        }
        Object::Array(items) => items.iter_mut().for_each(disable_web_links),
        _ => {}
    }
}

fn load_pdf(pdf: &[u8]) -> Result<Document, String> {
    if pdf.len() > MAX_PDF || !pdf.starts_with(b"%PDF-") {
        return Err("Choose a PDF of at most 25 MiB.".into());
    }
    let mut doc = Document::load_mem(pdf).map_err(|e| format!("Invalid PDF: {e}"))?;
    if doc.is_encrypted() {
        return Err("Unlock the PDF and save an unencrypted copy first.".into());
    }
    if doc.xref_recovery.is_some() {
        return Err("The PDF required repair. Save a clean copy and try again.".into());
    }
    let pages = doc.get_pages();
    if pages.is_empty() || pages.len() > MAX_PAGES {
        return Err("Choose a PDF with 1–200 pages.".into());
    }
    for object in doc.objects.values_mut() {
        disable_web_links(object);
    }
    for object in doc.objects.values() {
        inspect_object(object, 0)?;
    }
    Ok(doc)
}

pub fn validate_pdf(pdf: &[u8]) -> Result<(), String> {
    let pdf = serialize_pdf(load_pdf(pdf)?)?;
    append_pdf(&mut vec![0; 6], &pdf)
}

pub fn validate_html(html: &[u8]) -> Result<(), String> {
    if html.is_empty() || html.len() > MAX_HTML {
        return Err("Choose a UTF-8 HTML document of at most 8 MiB.".into());
    }
    let source = std::str::from_utf8(html).map_err(|_| "Save the HTML as UTF-8 and try again.")?;
    let lower = source.to_ascii_lowercase();
    if ![
        "<!doctype html",
        "<html",
        "<body",
        "<div",
        "<p",
        "<h1",
        "<main",
        "<section",
    ]
    .iter()
    .any(|marker| lower.contains(marker))
    {
        return Err("Choose an HTML document with visible markup.".into());
    }
    let parsed = Html::parse_document(source);
    let all = Selector::parse("*").expect("static selector");
    for element in parsed.select(&all) {
        let name = element.value().name();
        if matches!(
            name,
            "script"
                | "iframe"
                | "frame"
                | "frameset"
                | "object"
                | "embed"
                | "form"
                | "base"
                | "link"
                | "svg"
                | "math"
                | "audio"
                | "video"
                | "source"
                | "template"
        ) {
            return Err(format!("HTML contains unsupported <{name}> content. Use a static, self-contained document."));
        }
        for (key, value) in element.value().attrs() {
            let key = key.to_ascii_lowercase();
            let value = value.trim();
            if key.starts_with("on")
                || matches!(
                    key.as_str(),
                    "http-equiv"
                        | "srcset"
                        | "action"
                        | "formaction"
                        | "ping"
                        | "download"
                        | "background"
                        | "xlink:href"
                )
            {
                return Err(format!(
                    "HTML attribute '{key}' is unsupported. Remove active or external content."
                ));
            }
            if key == "href" && !value.starts_with('#') {
                return Err("HTML links must point to local document anchors.".into());
            }
            if key == "src"
                && !(name == "img"
                    && [
                        "data:image/jpeg;base64,",
                        "data:image/png;base64,",
                        "data:image/gif;base64,",
                        "data:image/webp;base64,",
                    ]
                    .iter()
                    .any(|prefix| value.to_ascii_lowercase().starts_with(prefix)))
            {
                return Err(
                    "Embed images as base64 data URLs. External HTML resources are unsupported."
                        .into(),
                );
            }
        }
    }
    Ok(())
}

fn append_comment(out: &mut Vec<u8>, content: &[u8]) -> Result<(), String> {
    let len =
        u16::try_from(content.len() + 2).map_err(|_| "JPEG comment exceeds its size limit.")?;
    out.extend_from_slice(&[0xff, 0xfe]);
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(content);
    Ok(())
}

// Relocate the table emitted by lopdf. Stream contents and PDF objects remain untouched.
fn serialize_pdf(mut doc: Document) -> Result<Vec<u8>, String> {
    doc.reference_table.cross_reference_type = XrefType::CrossReferenceTable;
    if matches!(doc.trailer.get(b"Type"), Ok(Object::Name(name)) if name == b"XRef") {
        for key in [
            b"Type".as_slice(),
            b"W",
            b"Index",
            b"Length",
            b"Filter",
            b"DecodeParms",
        ] {
            doc.trailer.remove(key);
        }
    }
    doc.trailer.remove(b"Prev");
    doc.trailer.remove(b"XRefStm");
    let mut pdf = Vec::new();
    doc.save_to(&mut pdf)
        .map_err(|e| format!("Could not rewrite PDF: {e}"))?;
    if [b"-->".as_slice(), b"--!>", b"<!--"]
        .iter()
        .any(|needle| pdf.windows(needle.len()).any(|w| w == *needle))
    {
        return Err("PDF contains bytes incompatible with the offline HTML view. Save a simplified PDF copy.".into());
    }
    Ok(pdf)
}

fn append_pdf(out: &mut Vec<u8>, pdf: &[u8]) -> Result<(), String> {
    let marker = b"startxref\n";
    let end = pdf
        .windows(marker.len())
        .rposition(|w| w == marker)
        .ok_or("Could not locate rewritten PDF index.")?;
    let xref: usize = std::str::from_utf8(&pdf[end + marker.len()..])
        .ok()
        .and_then(|s| s.lines().next())
        .and_then(|s| s.parse().ok())
        .ok_or("Invalid rewritten PDF index.")?;
    if !pdf.get(xref..).is_some_and(|s| s.starts_with(b"xref\n")) {
        return Err("Rewritten PDF does not contain a cross-reference table.".into());
    }
    // PDF readers that locate the header after the JPEG prefix measure offsets
    // from that header.
    let offset = out.len() - 6;
    out.extend_from_slice(&pdf[..xref]);
    let table = &pdf[xref..end];
    for bytes in table.split_inclusive(|b| *b == b'\n') {
        if bytes.len() >= 18
            && bytes[..10].iter().all(u8::is_ascii_digit)
            && bytes[10] == b' '
            && bytes[17] == b'n'
        {
            let original: usize = std::str::from_utf8(&bytes[..10])
                .map_err(|_| "Invalid PDF index offset.")?
                .parse()
                .map_err(|_| "Invalid PDF index offset.")?;
            out.extend_from_slice(format!("{:010}", original + offset).as_bytes());
            out.extend_from_slice(&bytes[10..]);
        } else {
            out.extend_from_slice(bytes);
        }
    }
    out.extend_from_slice(format!("startxref\n{}\n", xref + offset).as_bytes());
    let eof = pdf[end + marker.len()..]
        .iter()
        .position(|b| *b == b'\n')
        .ok_or("Invalid PDF trailer.")?;
    out.extend_from_slice(&pdf[end + marker.len() + eof + 1..]);
    Ok(())
}

fn assemble(jpeg: &[u8], pdf: &[u8], html: &[u8]) -> Result<PreparedExport, String> {
    let mut out = vec![0xff, 0xd8];
    let header = b"%PDF-1.7\n<!doctype html><html><head><meta charset=\"utf-8\"><meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data:; font-src data:; frame-src 'self' about:; base-uri 'none'; form-action 'none'\"><title>PolyMe document</title><style>html,body,iframe{width:100%;height:100%;margin:0;border:0;display:block}</style></head><body><!--";
    append_comment(&mut out, header)?;
    for chunk in STANDARD.encode(html).as_bytes().chunks(48_000) {
        let mut segment = b"--><script type=\"application/octet-stream\">".to_vec();
        segment.extend_from_slice(chunk);
        segment.extend_from_slice(b"</script><!--");
        append_comment(&mut out, &segment)?;
    }
    let bootstrap = b"--><script>const s=Array.from(document.querySelectorAll('script[type=\"application/octet-stream\"]'),e=>e.textContent).join('');const b=Uint8Array.from(atob(s),c=>c.charCodeAt(0));const f=document.createElement('iframe');f.setAttribute('sandbox','');f.title='Imported document';f.style='position:fixed;inset:0;width:100vw;height:100vh;border:0;display:block';const policy=`<!doctype html><html><head><meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'; img-src data:; font-src data:; base-uri 'none'; form-action 'none'\"></head>`;f.srcdoc=policy+new TextDecoder().decode(b);document.body.replaceChildren(f);</script></body></html><!--";
    append_comment(&mut out, bootstrap)?;
    out.extend_from_slice(&jpeg[2..]);
    out.push(b'\n');
    let pdf_start = out.len();
    append_pdf(&mut out, pdf)?;
    let pdf_bytes = out.len() - pdf_start;
    let estimate = SizeEstimate {
        total_bytes: out.len(),
        jpeg_bytes: jpeg.len(),
        pdf_bytes,
        html_bytes: html.len(),
        overhead_bytes: out.len() - jpeg.len() - pdf_bytes - html.len(),
    };
    Ok(PreparedExport {
        bytes: out,
        estimate,
    })
}

fn prepare_jpeg(
    source: &image::DynamicImage,
    quality: u8,
    max_edge: u32,
) -> Result<Vec<u8>, String> {
    let resized;
    let image = if max_edge != 0 && source.width().max(source.height()) > max_edge {
        resized = source.resize(max_edge, max_edge, FilterType::Lanczos3);
        &resized
    } else {
        source
    };
    let mut bytes = Vec::new();
    JpegEncoder::new_with_quality(&mut bytes, quality)
        .encode_image(image)
        .map_err(|e| format!("Could not prepare JPEG: {e}"))?;
    validate_export_image(&bytes)?;
    Ok(bytes)
}

fn prepare_pdf(doc: Document, compress: bool) -> Result<Vec<u8>, String> {
    if !compress {
        return serialize_pdf(doc);
    }
    let baseline = serialize_pdf(doc.clone())?;
    let mut compressed = doc;
    compressed.compress();
    match serialize_pdf(compressed) {
        Ok(candidate) if candidate.len() < baseline.len() => Ok(candidate),
        _ => Ok(baseline),
    }
}

pub fn prepare(
    jpeg: &[u8],
    pdf: &[u8],
    html: &[u8],
    settings: ExportSettings,
) -> Result<PreparedExport, String> {
    settings.validate()?;
    let image = decode_jpeg(jpeg)?;
    validate_export_image(jpeg)?;
    let doc = load_pdf(pdf)?;
    validate_html(html)?;
    match settings.mode {
        ExportMode::Preserve => assemble(jpeg, &prepare_pdf(doc, false)?, html),
        ExportMode::Custom => {
            let prepared = prepare_jpeg(&image, settings.quality, settings.max_edge)?;
            assemble(&prepared, &prepare_pdf(doc, settings.compress_pdf)?, html)
        }
        ExportMode::Optimize => {
            let original_pdf = serialize_pdf(doc.clone())?;
            let baseline = assemble(jpeg, &original_pdf, html)?;
            let prepared = prepare_jpeg(&image, 78, 1600)
                .ok()
                .filter(|bytes| bytes.len() < jpeg.len());
            let mut compressed = doc;
            compressed.compress();
            let compressed_pdf = serialize_pdf(compressed)
                .ok()
                .filter(|bytes| bytes.len() < original_pdf.len());
            if prepared.is_none() && compressed_pdf.is_none() {
                return Ok(baseline);
            }
            let candidate = assemble(
                prepared.as_deref().unwrap_or(jpeg),
                compressed_pdf.as_deref().unwrap_or(&original_pdf),
                html,
            );
            match candidate {
                Ok(candidate) if candidate.bytes.len() < baseline.bytes.len() => Ok(candidate),
                _ => Ok(baseline),
            }
        }
    }
}

#[cfg(test)]
fn export(jpeg: &[u8], pdf: &[u8], html: &[u8]) -> Result<Vec<u8>, String> {
    prepare(jpeg, pdf, html, ExportSettings::default()).map(|prepared| prepared.bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::{dictionary, Stream};

    fn fixture_pdf() -> Vec<u8> {
        let mut doc = Document::with_version("1.7");
        let pages = doc.new_object_id();
        let font = doc.add_object(dictionary! {
            "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica"
        });
        let mut kids = Vec::new();
        for text in ["First page: Alpine survey", "Second page: River survey"] {
            let stream = format!(
                "BT /F1 12 Tf 72 720 Td ({text}) Tj ET\n{}",
                "% padding\n".repeat(2048)
            );
            let contents = doc.add_object(Stream::new(dictionary! {}, stream.into_bytes()));
            let page = doc.add_object(dictionary! {
                "Type" => "Page", "Parent" => pages,
                "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
                "Resources" => dictionary! { "Font" => dictionary! { "F1" => font } },
                "Contents" => contents
            });
            kids.push(Object::Reference(page));
        }
        doc.objects.insert(
            pages,
            dictionary! {
                "Type" => "Pages", "Kids" => kids, "Count" => 2
            }
            .into(),
        );
        let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
        doc.trailer.set("Root", catalog);
        let mut bytes = Vec::new();
        doc.save_to(&mut bytes).unwrap();
        bytes
    }

    #[test]
    fn rejects_invalid_and_active_inputs() {
        assert!(validate_pdf(b"not a PDF").is_err());
        assert!(validate_html(b"plain text").is_err());
        assert!(validate_html(b"<html><script>alert(1)</script></html>").is_err());
        assert!(validate_html(b"<p onclick='x()'>Hello</p>").is_err());
        assert!(validate_html(b"<img src='https://example.com/a.png'>").is_err());
        assert!(validate_html(b"<p style='color:teal'>Hello</p>").is_ok());
    }

    #[test]
    fn accepts_static_pdf_with_web_link() {
        let mut doc = load_pdf(&fixture_pdf()).unwrap();
        let action = doc.add_object(
            dictionary! { "S" => "URI", "URI" => Object::string_literal("https://example.com") },
        );
        let _annotation =
            doc.add_object(dictionary! { "Type" => "Annot", "Subtype" => "Link", "A" => action });
        let mut bytes = Vec::new();
        doc.save_to(&mut bytes).unwrap();
        assert!(validate_pdf(&bytes).is_ok());
    }

    fn large_jpeg() -> Vec<u8> {
        let mut seed = 17u32;
        let image = image::RgbImage::from_fn(1800, 240, |_, _| {
            let mut channels = [0; 3];
            for channel in &mut channels {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                *channel = (seed >> 24) as u8;
            }
            image::Rgb(channels)
        });
        let mut bytes = Vec::new();
        JpegEncoder::new_with_quality(&mut bytes, 95)
            .encode_image(&image)
            .unwrap();
        bytes
    }

    #[test]
    fn settings_prepare_real_sizes_without_mutating_sources() {
        let jpeg = large_jpeg();
        let pdf = fixture_pdf();
        let html = b"<html><body><h1>Offline portfolio marker</h1></body></html>";
        let original = (jpeg.clone(), pdf.clone(), html.to_vec());
        let preserve = prepare(&jpeg, &pdf, html, ExportSettings::default()).unwrap();
        let optimize = prepare(
            &jpeg,
            &pdf,
            html,
            ExportSettings {
                mode: ExportMode::Optimize,
                ..ExportSettings::default()
            },
        )
        .unwrap();
        let custom = prepare(
            &jpeg,
            &pdf,
            html,
            ExportSettings {
                mode: ExportMode::Custom,
                quality: 60,
                max_edge: 100,
                compress_pdf: false,
            },
        )
        .unwrap();
        assert!(optimize.bytes.len() <= preserve.bytes.len());
        assert!(optimize.estimate.pdf_bytes < preserve.estimate.pdf_bytes);
        let dimensions = |bytes: &[u8]| {
            let image = decode_jpeg(bytes).unwrap();
            (image.width(), image.height())
        };
        assert_eq!(dimensions(&preserve.bytes), (1800, 240));
        assert_eq!(dimensions(&optimize.bytes).0, 1600);
        assert_eq!(dimensions(&custom.bytes).0, 100);
        for result in [&preserve, &optimize, &custom] {
            let e = result.estimate;
            assert_eq!(e.total_bytes, result.bytes.len());
            assert_eq!(
                e.total_bytes,
                e.jpeg_bytes + e.pdf_bytes + e.html_bytes + e.overhead_bytes
            );
        }
        assert_eq!((jpeg, pdf, html.to_vec()), original);
        if std::env::var_os("POLYME_WRITE_VERIFICATION").is_some() {
            let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../work/verification");
            std::fs::create_dir_all(&dir).unwrap();
            for (name, result) in [
                ("preserve", preserve),
                ("optimize", optimize),
                ("custom", custom),
            ] {
                std::fs::write(dir.join(format!("{name}.polyme-test")), result.bytes).unwrap();
            }
        }
    }

    #[test]
    fn custom_settings_do_not_upscale_and_validate_ranges() {
        let jpeg = crate::feasibility::fixture_jpeg().unwrap();
        let pdf = fixture_pdf();
        let html = b"<p>Small document</p>";
        let settings = ExportSettings {
            mode: ExportMode::Custom,
            max_edge: 8192,
            ..ExportSettings::default()
        };
        let result = prepare(&jpeg, &pdf, html, settings).unwrap();
        let image = decode_jpeg(&result.bytes).unwrap();
        assert_eq!((image.width(), image.height()), (320, 180));
        assert!(prepare(
            &jpeg,
            &pdf,
            html,
            ExportSettings {
                quality: 0,
                ..settings
            }
        )
        .is_err());
        assert!(prepare(
            &jpeg,
            &pdf,
            html,
            ExportSettings {
                quality: 101,
                ..settings
            }
        )
        .is_err());
        assert!(prepare(
            &jpeg,
            &pdf,
            html,
            ExportSettings {
                max_edge: 8193,
                ..settings
            }
        )
        .is_err());
    }

    #[test]
    fn custom_pdf_compression_is_independent_of_jpeg_quality() {
        let jpeg = crate::feasibility::fixture_jpeg().unwrap();
        let pdf = fixture_pdf();
        let html = b"<p>Offline</p>";
        let settings = ExportSettings {
            mode: ExportMode::Custom,
            quality: 65,
            compress_pdf: false,
            ..ExportSettings::default()
        };
        let plain = prepare(&jpeg, &pdf, html, settings).unwrap();
        let compressed = prepare(
            &jpeg,
            &pdf,
            html,
            ExportSettings {
                compress_pdf: true,
                ..settings
            },
        )
        .unwrap();
        assert_eq!(plain.estimate.jpeg_bytes, compressed.estimate.jpeg_bytes);
        assert!(compressed.estimate.pdf_bytes < plain.estimate.pdf_bytes);
    }

    #[test]
    fn exports_multipage_document_and_recovers_assets() {
        let jpeg = crate::feasibility::fixture_jpeg().unwrap();
        let pdf = fixture_pdf();
        let html = format!("<!doctype html><html><head><style>h1{{color:teal}}</style></head><body><h1>Offline portfolio marker</h1><p>{}</p></body></html>", "Example text. ".repeat(5000)).into_bytes();
        assert_eq!(load_pdf(&pdf).unwrap().get_pages().len(), 2);
        assert!(validate_pdf(&pdf).is_ok());
        let bytes = export(&jpeg, &pdf, &html).unwrap();
        let decoded = decode_jpeg(&bytes).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (320, 180));
        let start = b"<script type=\"application/octet-stream\">";
        let end = b"</script>";
        let mut remaining = bytes.as_slice();
        let mut encoded = Vec::new();
        while let Some(pos) = remaining.windows(start.len()).position(|w| w == start) {
            remaining = &remaining[pos + start.len()..];
            let stop = remaining.windows(end.len()).position(|w| w == end).unwrap();
            encoded.extend_from_slice(&remaining[..stop]);
            remaining = &remaining[stop + end.len()..];
        }
        assert_eq!(STANDARD.decode(encoded).unwrap(), html);
        if std::env::var_os("POLYME_WRITE_VERIFICATION").is_some() {
            let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../work/verification");
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("combined.polyme-test"), &bytes).unwrap();
        }
    }
}
