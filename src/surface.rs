//! Bitmapa nakładki (premultiplied BGRA) i wyświetlanie przez UpdateLayeredWindow.
//! Rysujemy tylko przy zmianie obrazu/rozmiaru; zmiana krycia to samo `present`.

use image::RgbaImage;
use image::imageops::{self, FilterType};
use std::ffi::c_void;
use windows::Win32::Foundation::{COLORREF, HWND, POINT, SIZE};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::{ULW_ALPHA, UpdateLayeredWindow};

/// Kolor ramki w trybie edycji (ARGB).
const BORDER: u32 = 0xFF22D3EE;
/// Półprzezroczyste tło pod przezroczystymi pikselami w trybie edycji, żeby dało się je chwycić.
const EDIT_FILL: u32 = 0x28000000;

pub struct Surface {
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    pub w: i32,
    pub h: i32,
}

impl Surface {
    pub fn new(src: &RgbaImage, w: u32, h: u32, edit: bool) -> Option<Self> {
        let resized;
        let img = if src.width() == w && src.height() == h {
            src
        } else {
            resized = imageops::resize(src, w, h, FilterType::Triangle);
            &resized
        };
        unsafe {
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w as i32,
                    biHeight: -(h as i32), // top-down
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
                return None;
            };
            let px = std::slice::from_raw_parts_mut(bits as *mut u32, (w * h) as usize);
            for (d, p) in px.iter_mut().zip(img.pixels()) {
                let [r, g, b, a] = p.0;
                *d = if edit && a == 0 {
                    EDIT_FILL
                } else {
                    let a32 = a as u32;
                    let pm = |c: u8| (c as u32 * a32 + 127) / 255;
                    (a32 << 24) | (pm(r) << 16) | (pm(g) << 8) | pm(b)
                };
            }
            if edit {
                let t = 3.min(w).min(h);
                for y in 0..h {
                    for x in 0..w {
                        if x < t || y < t || x >= w - t || y >= h - t {
                            px[(y * w + x) as usize] = BORDER;
                        }
                    }
                }
            }
            let old = SelectObject(dc, bmp.into());
            Some(Self { dc, bmp, old, w: w as i32, h: h as i32 })
        }
    }

    pub fn present(&self, hwnd: HWND, x: i32, y: i32, opacity_pct: u32) {
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: (opacity_pct.min(100) * 255 / 100) as u8,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        unsafe {
            let _ = UpdateLayeredWindow(
                hwnd,
                None,
                Some(&POINT { x, y }),
                Some(&SIZE { cx: self.w, cy: self.h }),
                Some(self.dc),
                Some(&POINT { x: 0, y: 0 }),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
        }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bmp.into());
            let _ = DeleteDC(self.dc);
        }
    }
}
