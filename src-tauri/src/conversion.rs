use crate::ExportFormat;
use base64::{engine::general_purpose::STANDARD, Engine};
use image::{
    codecs::jpeg::{JpegDecoder, JpegEncoder},
    DynamicImage, ImageDecoder,
};
use lopdf::{dictionary, Document, Object, Stream};
use std::{io::Cursor, time::Duration};

const MAX_INPUT: usize = 128 * 1024 * 1024;
const MAX_OUTPUT: usize = 128 * 1024 * 1024;
const MAX_IMAGE_PIXELS: u64 = 24_000_000;
const MAX_PAGE_PIXELS: u64 = 12_000_000;
const MAX_TOTAL_PIXELS: u64 = 100_000_000;
const MAX_PAGES: u32 = 80;

#[derive(Debug)]
pub(crate) enum Converted {
    Single(Vec<u8>),
    JpegPages(Vec<Vec<u8>>),
}

pub(crate) fn convert_without_html(
    source: ExportFormat,
    target: ExportFormat,
    bytes: &[u8],
) -> Result<Converted, String> {
    use ExportFormat::*;
    if bytes.is_empty() || bytes.len() > MAX_INPUT {
        return Err("Input is empty or exceeds 128 MiB.".into());
    }
    match (source, target) {
        (Jpeg, Pdf | Html) => {
            let image = decode_jpeg(bytes)?;
            let jpeg = encode_jpeg(&image)?;
            let output = match target {
                Pdf => image_pdf(&jpeg, image.width(), image.height())?,
                Html => image_html(&[jpeg])?,
                _ => unreachable!(),
            };
            Ok(Converted::Single(output))
        }
        (Pdf, Jpeg | Html) => {
            if !bytes.starts_with(b"%PDF-") {
                return Err("Invalid PDF signature.".into());
            }
            let pages = rasterize_pdf(bytes)?;
            match target {
                Html => Ok(Converted::Single(image_html(&pages)?)),
                Jpeg if pages.len() == 1 => {
                    Ok(Converted::Single(pages.into_iter().next().unwrap()))
                }
                Jpeg => Ok(Converted::JpegPages(pages)),
                _ => unreachable!(),
            }
        }
        _ => Err("Unsupported conversion pair.".into()),
    }
}

fn decode_jpeg(bytes: &[u8]) -> Result<DynamicImage, String> {
    if !bytes.starts_with(&[0xff, 0xd8]) {
        return Err("Invalid JPEG signature.".into());
    }
    let mut decoder =
        JpegDecoder::new(Cursor::new(bytes)).map_err(|e| format!("Invalid JPEG: {e}"))?;
    let (width, height) = decoder.dimensions();
    if width == 0 || height == 0 || u64::from(width) * u64::from(height) > MAX_IMAGE_PIXELS {
        return Err("JPEG exceeds the 24 megapixel limit.".into());
    }
    let orientation = decoder
        .orientation()
        .map_err(|e| format!("Invalid JPEG metadata: {e}"))?;
    let mut image =
        DynamicImage::from_decoder(decoder).map_err(|e| format!("Could not decode JPEG: {e}"))?;
    image.apply_orientation(orientation);
    Ok(image)
}

fn encode_jpeg(image: &DynamicImage) -> Result<Vec<u8>, String> {
    let mut jpeg = Vec::new();
    JpegEncoder::new_with_quality(&mut jpeg, 92)
        .encode_image(&DynamicImage::ImageRgb8(image.to_rgb8()))
        .map_err(|e| format!("Could not encode JPEG: {e}"))?;
    if jpeg.len() > MAX_OUTPUT {
        return Err("JPEG output exceeds 128 MiB.".into());
    }
    Ok(jpeg)
}

fn image_pdf(jpeg: &[u8], width: u32, height: u32) -> Result<Vec<u8>, String> {
    // Keep the page within the PDF specification's usual 14,400-point limit.
    let scale = 0.75_f64.min(14_400.0 / f64::from(width.max(height)));
    let w = f64::from(width) * scale;
    let h = f64::from(height) * scale;
    let mut doc = Document::with_version("1.5");
    let pages = doc.new_object_id();
    let image = doc.add_object(Stream::new(
        dictionary! {
            "Type" => "XObject", "Subtype" => "Image",
            "Width" => i64::from(width), "Height" => i64::from(height),
            "ColorSpace" => "DeviceRGB", "BitsPerComponent" => 8,
            "Filter" => "DCTDecode",
        },
        jpeg.to_vec(),
    ));
    let contents = doc.add_object(Stream::new(
        dictionary! {},
        format!("q {w} 0 0 {h} 0 0 cm /Im0 Do Q").into_bytes(),
    ));
    let page = doc.add_object(dictionary! {
        "Type" => "Page", "Parent" => pages,
        "MediaBox" => vec![0.into(), 0.into(), Object::Real(w), Object::Real(h)],
        "Resources" => dictionary! { "XObject" => dictionary! { "Im0" => image } },
        "Contents" => contents,
    });
    doc.objects.insert(
        pages,
        dictionary! {
            "Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1,
        }
        .into(),
    );
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
    doc.trailer.set("Root", catalog);
    let mut output = Vec::new();
    doc.save_to(&mut output)
        .map_err(|e| format!("Could not create PDF: {e}"))?;
    if output.len() > MAX_OUTPUT {
        return Err("PDF output exceeds 128 MiB.".into());
    }
    Ok(output)
}

fn image_html(pages: &[Vec<u8>]) -> Result<Vec<u8>, String> {
    let mut html = String::from("<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>Converted document</title><style>body{margin:0;background:#eee}img{display:block;max-width:100%;height:auto;margin:0 auto 12px;background:white}</style></head><body>");
    for (index, page) in pages.iter().enumerate() {
        let encoded_len = base64::encoded_len(page.len(), true).ok_or("HTML size overflow.")?;
        if html.len().saturating_add(encoded_len).saturating_add(128) > MAX_OUTPUT {
            return Err("HTML output exceeds 128 MiB.".into());
        }
        html.push_str(&format!(
            "<img alt=\"Page {}\" src=\"data:image/jpeg;base64,",
            index + 1
        ));
        STANDARD.encode_string(page, &mut html);
        html.push_str("\">");
    }
    html.push_str("</body></html>");
    Ok(html.into_bytes())
}

#[cfg(windows)]
fn rasterize_pdf(bytes: &[u8]) -> Result<Vec<Vec<u8>>, String> {
    use std::sync::{mpsc, Mutex};
    static RENDER_LOCK: Mutex<()> = Mutex::new(());
    let bytes = bytes.to_vec();
    let (sender, receiver) = mpsc::sync_channel(1);
    std::thread::spawn(move || {
        let result = match RENDER_LOCK.try_lock() {
            Ok(_guard) => windows_pdf::render(&bytes),
            Err(_) => Err("Another PDF conversion is still running.".into()),
        };
        let _ = sender.send(result);
    });
    receiver
        .recv_timeout(Duration::from_secs(60))
        .map_err(|_| "PDF rendering timed out or stopped unexpectedly.".to_string())?
}

#[cfg(not(windows))]
fn rasterize_pdf(_: &[u8]) -> Result<Vec<Vec<u8>>, String> {
    Err("PDF rendering requires Windows.".into())
}

#[cfg(windows)]
mod windows_pdf;

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage};
    #[cfg(windows)]
    static PDF_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn fixture_jpeg() -> Vec<u8> {
        let image = DynamicImage::ImageRgb8(RgbImage::from_pixel(24, 12, Rgb([220, 30, 20])));
        encode_jpeg(&image).unwrap()
    }

    fn single(result: Converted) -> Vec<u8> {
        match result {
            Converted::Single(bytes) => bytes,
            Converted::JpegPages(_) => panic!("Expected a single output"),
        }
    }

    #[test]
    fn jpeg_converts_to_pdf_and_offline_html() {
        let jpeg = fixture_jpeg();
        let pdf =
            single(convert_without_html(ExportFormat::Jpeg, ExportFormat::Pdf, &jpeg).unwrap());
        let document = Document::load_mem(&pdf).unwrap();
        assert_eq!(document.get_pages().len(), 1);
        let page_id = *document.get_pages().values().next().unwrap();
        let page = document.get_object(page_id).unwrap().as_dict().unwrap();
        let rect = page.get(b"MediaBox").unwrap().as_array().unwrap();
        assert_eq!(rect[2].as_float().unwrap(), 18.0);
        assert_eq!(rect[3].as_float().unwrap(), 9.0);

        let html =
            single(convert_without_html(ExportFormat::Jpeg, ExportFormat::Html, &jpeg).unwrap());
        let html = String::from_utf8(html).unwrap();
        let data = html
            .split("data:image/jpeg;base64,")
            .nth(1)
            .unwrap()
            .split('"')
            .next()
            .unwrap();
        let embedded = STANDARD.decode(data).unwrap();
        assert_eq!(decode_jpeg(&embedded).unwrap().width(), 24);
    }

    #[test]
    fn jpeg_exif_orientation_is_applied() {
        let jpeg = fixture_jpeg();
        // Little-endian TIFF with Orientation = 6 (90 degrees clockwise).
        let exif = b"Exif\0\0II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0";
        let mut oriented = vec![0xff, 0xd8, 0xff, 0xe1];
        oriented.extend_from_slice(&((exif.len() + 2) as u16).to_be_bytes());
        oriented.extend_from_slice(exif);
        oriented.extend_from_slice(&jpeg[2..]);
        let decoded = decode_jpeg(&oriented).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (12, 24));
    }

    #[test]
    fn rejects_invalid_and_unsupported_inputs() {
        assert!(convert_without_html(ExportFormat::Jpeg, ExportFormat::Pdf, b"bad").is_err());
        assert!(
            convert_without_html(ExportFormat::Jpeg, ExportFormat::Html, &[0xff, 0xd8]).is_err()
        );
        assert!(convert_without_html(ExportFormat::Pdf, ExportFormat::Jpeg, b"bad").is_err());
        assert!(convert_without_html(ExportFormat::Html, ExportFormat::Pdf, b"hello").is_err());
        assert!(
            convert_without_html(ExportFormat::Jpeg, ExportFormat::Jpeg, &fixture_jpeg()).is_err()
        );
    }

    #[test]
    fn rejects_oversized_jpeg_before_decoding() {
        let mut jpeg = fixture_jpeg();
        let marker = jpeg
            .windows(2)
            .position(|bytes| bytes == [0xff, 0xc0])
            .unwrap();
        jpeg[marker + 5..marker + 9].copy_from_slice(&[0xff, 0xff, 0xff, 0xff]);
        let error = convert_without_html(ExportFormat::Jpeg, ExportFormat::Pdf, &jpeg).unwrap_err();
        assert!(error.contains("megapixel"));
    }

    #[cfg(windows)]
    fn fixture_pdf() -> Vec<u8> {
        let mut doc = Document::with_version("1.5");
        let pages = doc.new_object_id();
        let mut kids = Vec::new();
        for color in ["1 0 0", "0 0 1"] {
            let contents = doc.add_object(Stream::new(
                dictionary! {},
                format!("{color} rg 0 0 100 150 re f").into_bytes(),
            ));
            let page = doc.add_object(dictionary! {
                "Type" => "Page", "Parent" => pages, "MediaBox" => vec![0.into(), 0.into(), 100.into(), 150.into()],
                "Resources" => dictionary! {}, "Contents" => contents,
            });
            kids.push(page.into());
        }
        doc.objects.insert(
            pages,
            dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => 2 }.into(),
        );
        let root = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
        doc.trailer.set("Root", root);
        let mut bytes = Vec::new();
        doc.save_to(&mut bytes).unwrap();
        bytes
    }

    #[cfg(windows)]
    #[test]
    fn pdf_renders_pages_in_order_and_embeds_them() {
        let _guard = PDF_TEST_LOCK.lock().unwrap();
        let pdf = fixture_pdf();
        let pages = match convert_without_html(ExportFormat::Pdf, ExportFormat::Jpeg, &pdf).unwrap()
        {
            Converted::JpegPages(pages) => pages,
            Converted::Single(_) => panic!("Expected two pages"),
        };
        assert_eq!(pages.len(), 2);
        let red = decode_jpeg(&pages[0]).unwrap().to_rgb8();
        let blue = decode_jpeg(&pages[1]).unwrap().to_rgb8();
        let red_center = red.get_pixel(red.width() / 2, red.height() / 2).0;
        let blue_center = blue.get_pixel(blue.width() / 2, blue.height() / 2).0;
        assert!(red_center[0] > 200 && red_center[1] < 50 && red_center[2] < 50);
        assert!(blue_center[2] > 200 && blue_center[0] < 50 && blue_center[1] < 50);
        let html =
            single(convert_without_html(ExportFormat::Pdf, ExportFormat::Html, &pdf).unwrap());
        assert_eq!(
            String::from_utf8(html)
                .unwrap()
                .matches("data:image/jpeg;base64,")
                .count(),
            2
        );
        assert!(
            convert_without_html(ExportFormat::Pdf, ExportFormat::Jpeg, b"%PDF-1.5\nbroken")
                .is_err()
        );
    }

    #[cfg(windows)]
    #[test]
    fn single_page_pdf_returns_single_jpeg() {
        let _guard = PDF_TEST_LOCK.lock().unwrap();
        let pdf = image_pdf(&fixture_jpeg(), 24, 12).unwrap();
        let jpeg =
            single(convert_without_html(ExportFormat::Pdf, ExportFormat::Jpeg, &pdf).unwrap());
        let image = decode_jpeg(&jpeg).unwrap();
        assert!(image.width() > image.height());
    }
}
