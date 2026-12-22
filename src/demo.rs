//! Sample image shown until the user loads their own, so the overlay is visible right after start.

use image::RgbaImage;
use std::ffi::c_void;
use windows::Win32::Foundation::{COLORREF, RECT};
use windows::Win32::Graphics::Gdi::*;
use windows::core::w;

const W: i32 = 760;
const H: i32 = 440;

/// COLORREF is 0x00BBGGRR.
const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    COLORREF((b as u32) << 16 | (g as u32) << 8 | r as u32)
}

pub fn image(mods: &str) -> RgbaImage {
    let title = "Nakładka działa";
    let body = format!(
        "To jest przykładowy obraz – kliknięcia przechodzą przez niego.\n\n\
         {mods}+V   wklej swój obraz ze schowka\n\
         {mods}+E   przesuń myszą / skaluj kółkiem ({mods}+X kończy)\n\
         {mods}+↑ / ↓   krycie\n\
         {mods}+O   ukryj / pokaż\n\n\
         Menu: ikona w zasobniku obok zegara."
    );
    unsafe {
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: W,
                biHeight: -H,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let dc = CreateCompatibleDC(None);
        let mut bits: *mut c_void = std::ptr::null_mut();
        let Ok(bmp) = CreateDIBSection(Some(dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0) else {
            let _ = DeleteDC(dc);
            return RgbaImage::from_pixel(W as u32, H as u32, image::Rgba([30, 30, 60, 255]));
        };
        let old_bmp = SelectObject(dc, bmp.into());

        let bg = CreateSolidBrush(rgb(24, 26, 48));
        FillRect(dc, &RECT { left: 0, top: 0, right: W, bottom: H }, bg);
        let _ = DeleteObject(bg.into());

        // Drawing-aid grid.
        let grid = CreatePen(PS_SOLID, 1, rgb(52, 56, 96));
        let old_pen = SelectObject(dc, grid.into());
        for x in (0..W).step_by(40) {
            let _ = MoveToEx(dc, x, 0, None);
            let _ = LineTo(dc, x, H);
        }
        for y in (0..H).step_by(40) {
            let _ = MoveToEx(dc, 0, y, None);
            let _ = LineTo(dc, W, y);
        }
        // Frame.
        let frame = CreatePen(PS_SOLID, 6, rgb(34, 211, 238));
        SelectObject(dc, frame.into());
        let old_brush = SelectObject(dc, GetStockObject(NULL_BRUSH));
        let _ = Rectangle(dc, 3, 3, W - 3, H - 3);
        SelectObject(dc, old_brush);
        SelectObject(dc, old_pen);
        let _ = DeleteObject(grid.into());
        let _ = DeleteObject(frame.into());

        SetBkMode(dc, TRANSPARENT);
        let font = |size: i32, weight: i32| {
            CreateFontW(
                -size, 0, 0, 0, weight, 0, 0, 0,
                DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY,
                0, w!("Segoe UI"),
            )
        };
        let big = font(40, 700);
        let small = font(22, 400);

        let old_font = SelectObject(dc, big.into());
        SetTextColor(dc, rgb(255, 255, 255));
        let mut t: Vec<u16> = title.encode_utf16().collect();
        let mut r = RECT { left: 0, top: 40, right: W, bottom: 100 };
        DrawTextW(dc, &mut t, &mut r, DT_CENTER | DT_SINGLELINE | DT_NOPREFIX);

        SelectObject(dc, small.into());
        SetTextColor(dc, rgb(210, 214, 255));
        let mut b: Vec<u16> = body.encode_utf16().collect();
        let mut r = RECT { left: 30, top: 120, right: W - 30, bottom: H - 20 };
        DrawTextW(dc, &mut b, &mut r, DT_CENTER | DT_NOPREFIX);

        SelectObject(dc, old_font);
        let _ = DeleteObject(big.into());
        let _ = DeleteObject(small.into());
        let _ = GdiFlush();

        // GDI leaves alpha at 0 – the whole card is opaque, overlay opacity is applied later.
        let px = std::slice::from_raw_parts(bits as *const u32, (W * H) as usize);
        let mut img = RgbaImage::new(W as u32, H as u32);
        for (d, &s) in img.pixels_mut().zip(px) {
            d.0 = [(s >> 16) as u8, (s >> 8) as u8, s as u8, 255];
        }

        SelectObject(dc, old_bmp);
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(dc);
        img
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn demo_has_text_and_frame() {
        let img = super::image("Ctrl+Shift");
        let distinct: std::collections::HashSet<_> = img.pixels().map(|p| p.0).collect();
        assert!(distinct.len() > 20, "card should contain drawn text, not a flat fill");
        if let Ok(out) = std::env::var("DEMO_PNG") {
            img.save(out).unwrap();
        }
    }
}
