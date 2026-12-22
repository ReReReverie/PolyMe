use super::{MAX_OUTPUT, MAX_PAGES, MAX_PAGE_PIXELS, MAX_TOTAL_PIXELS};
use image::{codecs::jpeg::JpegDecoder, ImageDecoder};
use std::io::Cursor;
use windows::{
    Data::Pdf::{PdfDocument, PdfPageRenderOptions},
    Graphics::Imaging::BitmapEncoder,
    Storage::Streams::{DataReader, DataWriter, InMemoryRandomAccessStream},
    Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED},
};

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { RoUninitialize() };
    }
}

fn native<T>(result: windows::core::Result<T>) -> Result<T, String> {
    result.map_err(|e| format!("PDF rendering failed: {e}"))
}

pub(super) fn render(bytes: &[u8]) -> Result<Vec<Vec<u8>>, String> {
    native(unsafe { RoInitialize(RO_INIT_MULTITHREADED) })?;
    let _apartment = Apartment;
    let input = native(InMemoryRandomAccessStream::new())?;
    let writer = native(DataWriter::CreateDataWriter(&native(
        input.GetOutputStreamAt(0),
    )?))?;
    native(writer.WriteBytes(bytes))?;
    native(native(writer.StoreAsync())?.join())?;
    native(writer.DetachStream())?;
    native(input.Seek(0))?;
    let document = native(native(PdfDocument::LoadFromStreamAsync(&input))?.join())
        .map_err(|e| format!("Invalid or password-protected PDF. {e}"))?;
    if native(document.IsPasswordProtected())? {
        return Err("Password-protected PDFs are unsupported. Remove the password first.".into());
    }
    let count = native(document.PageCount())?;
    if count == 0 || count > MAX_PAGES {
        return Err("PDF must contain between 1 and 80 pages.".into());
    }
    let mut pages = Vec::with_capacity(count as usize);
    let mut total_pixels = 0u64;
    let mut total_bytes = 0usize;
    for index in 0..count {
        let page = native(document.GetPage(index))?;
        let size = native(page.Size())?;
        let (width, height) = dimensions(size.Width, size.Height)?;
        total_pixels += u64::from(width) * u64::from(height);
        if total_pixels > MAX_TOTAL_PIXELS {
            return Err("PDF exceeds the total rendered pixel limit.".into());
        }
        let options = native(PdfPageRenderOptions::new())?;
        native(options.SetDestinationWidth(width))?;
        native(options.SetDestinationHeight(height))?;
        native(options.SetBitmapEncoderId(native(BitmapEncoder::JpegEncoderId())?))?;
        let output = native(InMemoryRandomAccessStream::new())?;
        native(native(page.RenderWithOptionsToStreamAsync(&output, &options))?.join())?;
        native(page.Close())?;
        let size = native(output.Size())?;
        if size == 0 || size > (MAX_OUTPUT - total_bytes) as u64 {
            return Err("Rendered PDF exceeds the 128 MiB output limit.".into());
        }
        let reader = native(DataReader::CreateDataReader(&native(
            output.GetInputStreamAt(0),
        )?))?;
        let loaded = native(native(reader.LoadAsync(size as u32))?.join())?;
        if u64::from(loaded) != size {
            return Err("Incomplete rendered PDF page.".into());
        }
        let mut jpeg = vec![0; size as usize];
        native(reader.ReadBytes(&mut jpeg))?;
        let decoder = JpegDecoder::new(Cursor::new(&jpeg))
            .map_err(|e| format!("Invalid rendered JPEG: {e}"))?;
        let (actual_width, actual_height) = decoder.dimensions();
        if actual_width != width || actual_height != height {
            return Err("Unexpected rendered page dimensions.".into());
        }
        total_bytes += jpeg.len();
        pages.push(jpeg);
    }
    Ok(pages)
}

fn dimensions(width: f32, height: f32) -> Result<(u32, u32), String> {
    if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
        return Err("PDF page has invalid dimensions.".into());
    }
    // Render at up to 1.5 times the PDF's Windows logical size.
    let scale = 1.5_f64
        .min(2400.0 / f64::from(width.max(height)))
        .min((MAX_PAGE_PIXELS as f64 / (f64::from(width) * f64::from(height))).sqrt());
    let w = (f64::from(width) * scale).round().max(1.0) as u32;
    let h = (f64::from(height) * scale).round().max(1.0) as u32;
    if u64::from(w) * u64::from(h) > MAX_PAGE_PIXELS {
        return Err("PDF page exceeds the rendered pixel limit.".into());
    }
    Ok((w, h))
}
