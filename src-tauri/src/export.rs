use crate::document::{decode_jpeg, encode_jpeg, validate_export_image, Fields};
use base64::{engine::general_purpose::STANDARD, Engine};
use fontdue::Font;
use image::{imageops, Rgb, RgbImage};
use std::fmt::Write as _;

fn escape_html(text: &str) -> String {
    let mut escaped = String::new();
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            '\n' => escaped.push_str("&#10;"),
            '\r' => escaped.push_str("&#13;"),
            '\t' => escaped.push_str("&#9;"),
            _ => escaped.push(character),
        }
    }
    escaped
}

fn wrap_text(text: &str, font: &Font, size: f32, width: f32) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let mut line = String::new();
        let mut line_width = 0.0;
        for word in paragraph.split_whitespace() {
            let word_width: f32 = word
                .chars()
                .map(|c| font.metrics(c, size).advance_width)
                .sum();
            let space = if line.is_empty() {
                0.0
            } else {
                font.metrics(' ', size).advance_width
            };
            if !line.is_empty() && line_width + space + word_width > width {
                lines.push(std::mem::take(&mut line));
                line_width = 0.0;
            }
            if !line.is_empty() {
                line.push(' ');
                line_width += font.metrics(' ', size).advance_width;
            }
            for character in word.chars() {
                let advance = font.metrics(character, size).advance_width;
                if !line.is_empty() && line_width + advance > width {
                    lines.push(std::mem::take(&mut line));
                    line_width = 0.0;
                }
                line.push(character);
                line_width += advance;
            }
        }
        lines.push(line);
    }
    lines
}

fn draw_lines(
    page: &mut RgbImage,
    font: &Font,
    lines: &[String],
    size: f32,
    x: i32,
    baseline: i32,
) {
    for (line_index, line) in lines.iter().enumerate() {
        let mut cursor = x as f32;
        let y = baseline + (line_index as f32 * size * 1.35) as i32;
        for character in line.chars() {
            let (metrics, bitmap) = font.rasterize(character, size);
            let left = cursor.round() as i32 + metrics.xmin;
            let top = y - metrics.ymin - metrics.height as i32;
            for row in 0..metrics.height {
                for column in 0..metrics.width {
                    let px = left + column as i32;
                    let py = top + row as i32;
                    if px >= 0 && py >= 0 && px < page.width() as i32 && py < page.height() as i32 {
                        let alpha = u16::from(bitmap[row * metrics.width + column]);
                        let pixel = page.get_pixel_mut(px as u32, py as u32);
                        for channel in &mut pixel.0 {
                            *channel =
                                ((u16::from(*channel) * (255 - alpha) + 24 * alpha) / 255) as u8;
                        }
                    }
                }
            }
            cursor += metrics.advance_width;
        }
    }
}

fn pdf_page(jpeg: &[u8], fields: &Fields) -> Result<Vec<u8>, String> {
    let font_path = std::path::PathBuf::from(
        std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into()),
    )
    .join("Fonts")
    .join("segoeui.ttf");
    let font_bytes = std::fs::read(font_path)
        .map_err(|e| format!("Could not load Windows Segoe UI for PDF: {e}"))?;
    let font = Font::from_bytes(font_bytes, fontdue::FontSettings::default())
        .map_err(|e| format!("Invalid PDF font: {e}"))?;
    if let Some(character) = fields
        .title
        .chars()
        .chain(fields.description.chars())
        .find(|c| !c.is_whitespace() && font.lookup_glyph_index(*c) == 0)
    {
        return Err(format!(
            "The PDF font cannot display '{character}'. Replace that character and export again."
        ));
    }
    let title = wrap_text(&fields.title, &font, 48.0, 1080.0);
    let description = wrap_text(&fields.description, &font, 30.0, 1080.0);
    if title.len() > 3 || description.len() > 16 {
        return Err(
            "PDF text exceeds the one-page layout. Shorten the title or description.".into(),
        );
    }
    let mut page = RgbImage::from_pixel(1200, 1600, Rgb([255, 255, 255]));
    draw_lines(&mut page, &font, &title, 48.0, 60, 85);
    let image = decode_jpeg(jpeg)?
        .resize(1080, 650, imageops::FilterType::Lanczos3)
        .to_rgb8();
    let image_y = 110 + (title.len() as u32 * 65);
    imageops::overlay(
        &mut page,
        &image,
        i64::from(60 + (1080 - image.width()) / 2),
        i64::from(image_y),
    );
    let description_y = image_y + image.height() + 55;
    if description_y as f32 + description.len() as f32 * 40.5 > 1540.0 {
        return Err("PDF text exceeds the one-page layout. Shorten the description.".into());
    }
    draw_lines(
        &mut page,
        &font,
        &description,
        30.0,
        60,
        description_y as i32,
    );
    encode_jpeg(&image::DynamicImage::ImageRgb8(page))
}

fn append_comment(output: &mut Vec<u8>, content: &[u8]) -> Result<(), String> {
    let length = u16::try_from(content.len() + 2).map_err(|_| "JPEG comment is too large.")?;
    output.extend_from_slice(&[0xff, 0xfe]);
    output.extend_from_slice(&length.to_be_bytes());
    output.extend_from_slice(content);
    Ok(())
}

pub fn export(jpeg: &[u8], fields: &Fields) -> Result<Vec<u8>, String> {
    fields.validate()?;
    validate_export_image(jpeg)?;
    let page = pdf_page(jpeg, fields)?;
    let mut output = vec![0xff, 0xd8];
    let first = format!(
        "%PDF-1.7\n%<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>{}</title><style>body{{margin:0;background:#102237;color:#eaf3ff;font:0/1 sans-serif}}main{{max-width:760px;margin:8vh auto;padding:32px;font:18px/1.5 'Segoe UI',sans-serif}}h1{{font-size:42px}}img{{width:100%;border-radius:14px}}p{{white-space:pre-wrap;color:#a8d4de}}</style></head><body><main><h1>{}</h1><img id=\"photo\" alt=\"Portfolio image\"><p>{}</p></main>",
        escape_html(&fields.title), escape_html(&fields.title), escape_html(&fields.description)
    );
    append_comment(&mut output, first.as_bytes())?;
    let encoded = STANDARD.encode(jpeg);
    for chunk in encoded.as_bytes().chunks(48_000) {
        let mut segment = b"<script type=\"application/octet-stream\">".to_vec();
        segment.extend_from_slice(chunk);
        segment.extend_from_slice(b"</script>");
        append_comment(&mut output, &segment)?;
    }
    append_comment(&mut output, b"<script>document.getElementById('photo').src='data:image/jpeg;base64,'+Array.from(document.querySelectorAll('script[type=\"application/octet-stream\"]'),e=>e.textContent).join('')</script></body></html><!--")?;
    let header_offset = 6;
    output.extend_from_slice(&jpeg[2..]);
    output.push(b'\n');
    let mut hex = String::with_capacity(page.len() * 2);
    for byte in &page {
        write!(&mut hex, "{byte:02X}").map_err(|e| e.to_string())?;
    }
    let content = "q 576 0 0 768 0 12 cm /Im1 Do Q\n";
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 576 792] /Resources << /XObject << /Im1 5 0 R >> >> /Contents 4 0 R >>".to_string(),
        format!("<< /Length {} >>\nstream\n{}endstream", content.len(), content),
        format!("<< /Type /XObject /Subtype /Image /Width 1200 /Height 1600 /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter [/ASCIIHexDecode /DCTDecode] /Length {} >>\nstream\n{}>\nendstream", hex.len() + 2, hex),
    ];
    let mut offsets = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        offsets.push(output.len() - header_offset);
        output.extend_from_slice(format!("{} 0 obj\n{}\nendobj\n", index + 1, object).as_bytes());
    }
    let xref = output.len() - header_offset;
    let mut trailer = String::from("xref\n0 6\n0000000000 65535 f \n");
    for offset in offsets {
        writeln!(&mut trailer, "{offset:010} 00000 n ").map_err(|e| e.to_string())?;
    }
    write!(
        &mut trailer,
        "trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n"
    )
    .map_err(|e| e.to_string())?;
    output.extend_from_slice(trailer.as_bytes());
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_untrusted_portfolio_text() {
        assert_eq!(
            escape_html("<script>&\"'\n"),
            "&lt;script&gt;&amp;&quot;&#39;&#10;"
        );
    }

    #[test]
    fn rejects_comment_terminators_before_rendering() {
        assert!(export(b"jpeg-->unsafe", &Fields::default()).is_err());
        assert!(export(b"jpeg--!>unsafe", &Fields::default()).is_err());
    }

    #[test]
    fn exports_large_replacement_in_multiple_comments() {
        let mut seed = 17u32;
        let image = RgbImage::from_fn(480, 480, |_, _| {
            let mut channels = [0; 3];
            for channel in &mut channels {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                *channel = (seed >> 24) as u8;
            }
            Rgb(channels)
        });
        let original = encode_jpeg(&image::DynamicImage::ImageRgb8(image)).unwrap();
        let jpeg = crate::document::import_jpeg(&original).unwrap();
        assert!(jpeg.len() > 65_536);
        let fields = Fields {
            title: "Replacement & portfolio".into(),
            ..Fields::default()
        };
        let bytes = export(&jpeg, &fields).unwrap();
        let decoded = decode_jpeg(&bytes).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (480, 480));
        let text = String::from_utf8_lossy(&bytes);
        let chunks: Vec<_> = text
            .split("<script type=\"application/octet-stream\">")
            .skip(1)
            .map(|part| part.split("</script>").next().unwrap())
            .collect();
        assert!(chunks.len() > 1);
        assert_eq!(STANDARD.decode(chunks.concat()).unwrap(), jpeg);
        assert!(text.contains("Replacement &amp; portfolio"));
        assert!(text.contains("/Count 1"));
    }
}
