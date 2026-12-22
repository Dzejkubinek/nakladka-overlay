//! Odczyt obrazu ze schowka: PNG (przeglądarki), skopiowany plik albo bitmapa (zrzuty ekranu).

use image::{ImageFormat, RgbaImage};
use std::path::PathBuf;
use windows::Win32::Foundation::{HGLOBAL, HWND};
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};
use windows::core::w;

const CF_DIB: u32 = 8;
const CF_HDROP: u32 = 15;

pub enum Clip {
    Image(RgbaImage),
    File(PathBuf),
}

pub fn read(owner: HWND) -> Result<Clip, String> {
    unsafe {
        let mut opened = false;
        for _ in 0..5 {
            if OpenClipboard(Some(owner)).is_ok() {
                opened = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
        if !opened {
            return Err("Schowek jest zajęty przez inny program.".into());
        }
        let r = read_open();
        let _ = CloseClipboard();
        r
    }
}

unsafe fn read_open() -> Result<Clip, String> {
    unsafe {
        let png = RegisterClipboardFormatW(w!("PNG"));
        if let Some(bytes) = bytes(png) {
            if let Ok(img) = image::load_from_memory_with_format(&bytes, ImageFormat::Png) {
                return Ok(Clip::Image(img.into_rgba8()));
            }
        }
        if IsClipboardFormatAvailable(CF_HDROP).is_ok() {
            if let Ok(h) = GetClipboardData(CF_HDROP) {
                let drop = HDROP(h.0);
                let mut buf = [0u16; 1024];
                let n = DragQueryFileW(drop, 0, Some(&mut buf)) as usize;
                if n > 0 {
                    return Ok(Clip::File(PathBuf::from(String::from_utf16_lossy(&buf[..n]))));
                }
            }
        }
        if let Some(dib) = bytes(CF_DIB) {
            return dib_to_image(&dib).ok_or_else(|| "Nie udało się odczytać bitmapy ze schowka.".into());
        }
        Err("W schowku nie ma obrazu. Skopiuj obrazek (PPM → Kopiuj obraz) albo zrób zrzut ekranu.".into())
    }
}

unsafe fn bytes(format: u32) -> Option<Vec<u8>> {
    unsafe {
        if format == 0 || IsClipboardFormatAvailable(format).is_err() {
            return None;
        }
        let h = GetClipboardData(format).ok()?;
        let g = HGLOBAL(h.0);
        let p = GlobalLock(g) as *const u8;
        if p.is_null() {
            return None;
        }
        let data = std::slice::from_raw_parts(p, GlobalSize(g)).to_vec();
        let _ = GlobalUnlock(g);
        Some(data)
    }
}

/// CF_DIB to plik BMP bez 14-bajtowego nagłówka – doklejamy go i dekodujemy jako BMP.
fn dib_to_image(dib: &[u8]) -> Option<Clip> {
    let u32_at = |o: usize| dib.get(o..o + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()));
    let header = u32_at(0)?;
    let bit_count = u16::from_le_bytes(dib.get(14..16)?.try_into().ok()?) as u32;
    let compression = u32_at(16)?;
    let clr_used = u32_at(32)?;
    let masks = match (header, compression) {
        (40, 3) => 12, // BI_BITFIELDS
        (40, 6) => 16, // BI_ALPHABITFIELDS
        _ => 0,
    };
    let colors = if clr_used > 0 {
        clr_used
    } else if bit_count <= 8 {
        1 << bit_count
    } else {
        0
    };
    let offset = 14 + header + masks + colors * 4;
    let total = 14 + dib.len() as u32;

    let mut bmp = Vec::with_capacity(total as usize);
    bmp.extend_from_slice(b"BM");
    bmp.extend_from_slice(&total.to_le_bytes());
    bmp.extend_from_slice(&[0; 4]);
    bmp.extend_from_slice(&offset.to_le_bytes());
    bmp.extend_from_slice(dib);

    let mut img = image::load_from_memory_with_format(&bmp, ImageFormat::Bmp).ok()?.into_rgba8();
    // Zrzuty ekranu często mają kanał alfa wyzerowany – traktujemy je jako nieprzezroczyste.
    if img.pixels().all(|p| p.0[3] == 0) {
        img.pixels_mut().for_each(|p| p.0[3] = 255);
    }
    Some(Clip::Image(img))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Plik BMP bez 14-bajtowego nagłówka to dokładnie to, co Windows trzyma w CF_DIB.
    fn as_dib(img: &image::DynamicImage) -> Vec<u8> {
        let mut bmp = std::io::Cursor::new(Vec::new());
        img.write_to(&mut bmp, ImageFormat::Bmp).unwrap();
        bmp.into_inner()[14..].to_vec()
    }

    #[test]
    fn dib_24bit_round_trip() {
        let mut src = image::RgbImage::new(7, 5);
        src.put_pixel(3, 2, image::Rgb([200, 10, 30]));
        let Some(Clip::Image(out)) = dib_to_image(&as_dib(&src.into())) else { panic!("brak obrazu") };
        assert_eq!((out.width(), out.height()), (7, 5));
        assert_eq!(out.get_pixel(3, 2).0, [200, 10, 30, 255]);
        assert_eq!(out.get_pixel(0, 0).0, [0, 0, 0, 255]);
    }

    #[test]
    fn dib_32bit_keeps_size() {
        let mut src = image::RgbaImage::new(4, 3);
        src.put_pixel(1, 1, image::Rgba([1, 2, 3, 255]));
        let Some(Clip::Image(out)) = dib_to_image(&as_dib(&src.into())) else { panic!("brak obrazu") };
        assert_eq!((out.width(), out.height()), (4, 3));
        assert_eq!(out.get_pixel(1, 1).0[..3], [1, 2, 3]);
    }
}
