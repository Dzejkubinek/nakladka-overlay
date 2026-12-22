//! Ikona w zasobniku systemowym, dymki z komunikatami i ikona rysowana w kodzie (bez plików zasobów).

use std::ffi::c_void;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const WM_TRAY: u32 = WM_APP + 1;

pub struct Tray {
    nid: NOTIFYICONDATAW,
}

fn copy_w(dst: &mut [u16], s: &str) {
    let n = dst.len() - 1;
    let mut i = 0;
    for c in s.encode_utf16().take(n) {
        dst[i] = c;
        i += 1;
    }
    dst[i] = 0;
}

impl Tray {
    pub fn new(hwnd: HWND, icon: HICON, tip: &str) -> Self {
        let mut nid = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: WM_TRAY,
            hIcon: icon,
            ..Default::default()
        };
        copy_w(&mut nid.szTip, tip);
        Self { nid }
    }

    pub fn add(&self) {
        unsafe {
            let _ = Shell_NotifyIconW(NIM_ADD, &self.nid);
        }
    }

    pub fn remove(&self) {
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &self.nid);
        }
    }

    pub fn set_tip(&mut self, tip: &str) {
        copy_w(&mut self.nid.szTip, tip);
        self.nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &self.nid);
        }
    }

    pub fn balloon(&mut self, title: &str, text: &str) {
        copy_w(&mut self.nid.szInfoTitle, title);
        copy_w(&mut self.nid.szInfo, text);
        self.nid.dwInfoFlags = NIIF_INFO;
        self.nid.uFlags = NIF_INFO;
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &self.nid);
        }
        self.nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    }
}

/// Ikona: indygo zaokrąglony kwadrat z dwiema nachodzącymi ramkami (warstwy).
pub fn make_icon() -> HICON {
    unsafe {
        let s = GetSystemMetrics(SM_CXSMICON).max(16);
        let sf = s as f32;
        let mut px = vec![0u32; (s * s) as usize];
        let rad = sf * 0.22;
        let line = (sf / 16.0).round().max(1.0);
        let inside_round = |x: f32, y: f32| {
            let cx = x.clamp(rad, sf - rad);
            let cy = y.clamp(rad, sf - rad);
            (x - cx).powi(2) + (y - cy).powi(2) <= rad * rad
        };
        let in_rect = |x: f32, y: f32, a: f32, b: f32| x >= sf * a && x < sf * b && y >= sf * a && y < sf * b;
        for y in 0..s {
            for x in 0..s {
                let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                if !inside_round(fx, fy) {
                    continue;
                }
                let mut c = 0xFF4F46E5u32;
                // tylna ramka (kontur)
                let (a, b) = (0.18, 0.62);
                if in_rect(fx, fy, a, b) && !(fx >= sf * a + line && fx < sf * b - line && fy >= sf * a + line && fy < sf * b - line) {
                    c = 0xFFFFFFFF;
                }
                // przednia warstwa (półprzezroczysta biel na indygo)
                if in_rect(fx, fy, 0.40, 0.84) {
                    c = 0xFFC9C7F7;
                }
                px[(y * s + x) as usize] = c;
            }
        }

        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: s,
                biHeight: -s,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let color = CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits, None, 0).unwrap_or_default();
        if !bits.is_null() {
            std::ptr::copy_nonoverlapping(px.as_ptr(), bits as *mut u32, px.len());
        }
        let mask_bits = vec![0u8; (((s + 15) / 16 * 2) * s) as usize];
        let mask = CreateBitmap(s, s, 1, 1, Some(mask_bits.as_ptr() as *const c_void));
        let info = ICONINFO { fIcon: true.into(), xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color };
        let icon = CreateIconIndirect(&info).unwrap_or_else(|_| LoadIconW(None, IDI_APPLICATION).unwrap_or_default());
        let _ = DeleteObject(color.into());
        let _ = DeleteObject(mask.into());
        icon
    }
}
