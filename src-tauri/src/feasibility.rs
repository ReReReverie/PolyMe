use base64::{engine::general_purpose::STANDARD, Engine};
use image::{codecs::jpeg::JpegEncoder, Rgb, RgbImage};
use std::fmt::Write as _;

const WIDTH: u32 = 320;
const HEIGHT: u32 = 180;

pub fn fixture_jpeg() -> Result<Vec<u8>, String> {
    let image = RgbImage::from_fn(WIDTH, HEIGHT, |x, y| {
        let ridge = 91.0 + 19.0 * (x as f64 / 29.0).sin() + 11.0 * (x as f64 / 13.0).sin();
        let foreground = 127.0 + 12.0 * (x as f64 / 38.0 + 1.2).sin();
        let color = if (y as f64) > foreground {
            [28, 91, 83]
        } else if (y as f64) > ridge {
            [65, 104, 126]
        } else if (x as i32 - 249).pow(2) + (y as i32 - 42).pow(2) < 17 * 17 {
            [255, 218, 139]
        } else {
            [64 + (y / 4) as u8, 130 + (y / 4) as u8, 180 + (y / 5) as u8]
        };
        Rgb(color)
    });
    let mut jpeg = Vec::new();
    JpegEncoder::new_with_quality(&mut jpeg, 85)
        .encode_image(&image)
        .map_err(|error| format!("Could not encode fixture: {error}"))?;
    Ok(jpeg)
}

pub fn export_fixture() -> Result<Vec<u8>, String> {
    let jpeg = fixture_jpeg()?;
    let html = format!(
        r#"%PDF-1.7
<!doctype html><html lang="en"><head><meta charset="utf-8"><title>PolyMe Landscape</title>
<style>body{{margin:0;background:#102237;font:0/1 sans-serif;color:#eaf3ff}}main{{max-width:760px;margin:8vh auto;padding:32px;font:18px/1.5 "Segoe UI",sans-serif}}h1{{font-size:42px;margin:0 0 18px}}img{{width:100%;border-radius:14px}}p{{color:#a8d4de}}</style>
</head><body><main><h1>PolyMe Landscape</h1><img alt="Synthetic mountain landscape" src="data:image/jpeg;base64,{}"><p>A synthetic landscape for offline viewer testing.</p></main></body></html><!--"#,
        STANDARD.encode(&jpeg)
    );
    let length = u16::try_from(html.len() + 2)
        .map_err(|_| "Fixture exceeds JPEG comment capacity".to_string())?;
    if jpeg.windows(3).any(|window| window == b"-->") {
        return Err("Fixture contains an HTML comment terminator".into());
    }
    let mut output = vec![0xff, 0xd8, 0xff, 0xfe];
    output.extend_from_slice(&length.to_be_bytes());
    let header_offset = output.len();
    output.extend_from_slice(html.as_bytes());
    if !jpeg.starts_with(&[0xff, 0xd8]) {
        return Err("Invalid JPEG fixture".into());
    }
    output.extend_from_slice(&jpeg[2..]);
    output.push(b'\n');

    // PDF offsets are measured from the PDF header for readers that locate it
    // after a leading JPEG prefix.
    let image_hex: String = jpeg.iter().map(|byte| format!("{byte:02X}")).collect();
    let content = "BT /F1 22 Tf 48 744 Td (PolyMe Landscape) Tj ET\nq 480 0 0 270 48 440 cm /Im1 Do Q\nBT /F1 12 Tf 48 412 Td (A synthetic landscape for offline viewer testing.) Tj ET\n";
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 576 792] /Resources << /Font << /F1 4 0 R >> /XObject << /Im1 6 0 R >> >> /Contents 5 0 R >>".to_string(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
        format!("<< /Length {} >>\nstream\n{}endstream", content.len(), content),
        format!("<< /Type /XObject /Subtype /Image /Width {WIDTH} /Height {HEIGHT} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter [/ASCIIHexDecode /DCTDecode] /Length {} >>\nstream\n{}>\nendstream", image_hex.len() + 2, image_hex),
    ];
    let mut offsets = Vec::with_capacity(objects.len());
    for (index, object) in objects.iter().enumerate() {
        offsets.push(output.len() - header_offset);
        output.extend_from_slice(format!("{} 0 obj\n{}\nendobj\n", index + 1, object).as_bytes());
    }
    let xref = output.len() - header_offset;
    let mut trailer = String::from("xref\n0 7\n0000000000 65535 f \n");
    for offset in offsets {
        writeln!(&mut trailer, "{offset:010} 00000 n ").map_err(|error| error.to_string())?;
    }
    write!(
        &mut trailer,
        "trailer\n<< /Size 7 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n"
    )
    .map_err(|error| error.to_string())?;
    output.extend_from_slice(trailer.as_bytes());
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixture_is_deterministic_and_jpeg_decodable() {
        let bytes = export_fixture().unwrap();
        assert_eq!(bytes, export_fixture().unwrap());
        let decoded =
            image::load_from_memory_with_format(&bytes, image::ImageFormat::Jpeg).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (WIDTH, HEIGHT));
        assert!(
            bytes
                .windows(8)
                .position(|window| window == b"%PDF-1.7")
                .unwrap()
                < 1024
        );
        assert!(bytes.windows(6).any(|window| window == b"</html"));
    }
}
