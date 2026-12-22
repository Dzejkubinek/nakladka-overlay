//! Nakładka – lekki overlay ze zdjęciem nad grą lub kalamburami.
//!
//! Jeden proces, jeden wątek, brak pętli renderującej: program śpi w `GetMessageW`
//! i budzi się tylko na skrót klawiszowy, menu w zasobniku albo przeciąganie w trybie edycji.

#![windows_subsystem = "windows"]

mod clipboard;
mod config;
mod demo;
mod imageio;
mod surface;
mod tray;

use clipboard::Clip;
use config::Config;
use image::RgbaImage;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering::Relaxed};
use surface::Surface;
use tray::{Tray, WM_TRAY};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Controls::Dialogs::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, PWSTR, w};

const APP_NAME: &str = "Nakładka";
const SAVE_TIMER: usize = 1;

// Identyfikatory skrótów globalnych.
const HK_TOGGLE: i32 = 1;
const HK_EDIT: i32 = 2;
const HK_OP_UP: i32 = 3;
const HK_OP_DOWN: i32 = 4;
const HK_BIGGER: i32 = 5;
const HK_SMALLER: i32 = 6;
const HK_PREV: i32 = 7;
const HK_NEXT: i32 = 8;
const HK_PASTE: i32 = 9;
const HK_EDIT_OFF: i32 = 10;

struct Hotkey {
    id: i32,
    vk: u32,
    repeat: bool,
    key: &'static str,
    what: &'static str,
}

const HOTKEYS: &[Hotkey] = &[
    Hotkey { id: HK_TOGGLE, vk: b'O' as u32, repeat: false, key: "O", what: "pokaż / ukryj nakładkę" },
    Hotkey { id: HK_EDIT, vk: b'E' as u32, repeat: false, key: "E", what: "tryb edycji (przesuwanie i skalowanie)" },
    Hotkey { id: HK_OP_UP, vk: VK_UP.0 as u32, repeat: true, key: "↑", what: "więcej krycia" },
    Hotkey { id: HK_OP_DOWN, vk: VK_DOWN.0 as u32, repeat: true, key: "↓", what: "mniej krycia" },
    Hotkey { id: HK_BIGGER, vk: VK_OEM_PLUS.0 as u32, repeat: true, key: "+", what: "powiększ" },
    Hotkey { id: HK_SMALLER, vk: VK_OEM_MINUS.0 as u32, repeat: true, key: "-", what: "pomniejsz" },
    Hotkey { id: HK_PREV, vk: VK_LEFT.0 as u32, repeat: false, key: "←", what: "poprzedni obraz z folderu" },
    Hotkey { id: HK_NEXT, vk: VK_RIGHT.0 as u32, repeat: false, key: "→", what: "następny obraz z folderu" },
    Hotkey { id: HK_PASTE, vk: b'V' as u32, repeat: false, key: "V", what: "wklej obraz ze schowka" },
    Hotkey { id: HK_EDIT_OFF, vk: b'X' as u32, repeat: false, key: "X", what: "zakończ tryb edycji" },
];

// Polecenia menu w zasobniku.
const ID_OPEN: usize = 100;
const ID_PASTE: usize = 101;
const ID_TOGGLE: usize = 102;
const ID_EDIT: usize = 103;
const ID_PREV: usize = 104;
const ID_NEXT: usize = 105;
const ID_HELP: usize = 106;
const ID_EXIT: usize = 107;
const ID_OPACITY: usize = 200; // 200 + procent

struct App {
    cfg: Config,
    ctrl: HWND,
    overlay: HWND,
    src: Option<RgbaImage>,
    surface: Option<Surface>,
    prev_fg: HWND,
    tray: Tray,
    wm_taskbar: u32,
}

static APP: AtomicPtr<App> = AtomicPtr::new(std::ptr::null_mut());
/// Osobno od `App`, bo czytane w WM_NCHITTEST, który może przyjść w trakcie innych wywołań.
static EDIT: AtomicBool = AtomicBool::new(false);

/// Program jest jednowątkowy, a `App` żyje do końca procesu.
fn app() -> &'static mut App {
    unsafe { &mut *APP.load(Relaxed) }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn main() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);

        let _mutex = CreateMutexW(None, false, w!("Local\\Nakladka-overlay"));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            MessageBoxW(
                None,
                w!("Nakładka już działa – jej ikona jest w zasobniku obok zegara."),
                w!("Nakładka"),
                MB_OK | MB_ICONINFORMATION,
            );
            return;
        }

        let hinst = HINSTANCE(GetModuleHandleW(None).unwrap_or_default().0);
        let ctrl_class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(ctrl_proc),
            hInstance: hinst,
            lpszClassName: w!("NakladkaCtrl"),
            ..Default::default()
        };
        let overlay_class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(overlay_proc),
            hInstance: hinst,
            hCursor: LoadCursorW(None, IDC_SIZEALL).unwrap_or_default(),
            lpszClassName: w!("NakladkaOverlay"),
            ..Default::default()
        };
        RegisterClassExW(&ctrl_class);
        RegisterClassExW(&overlay_class);

        // Ukryte okno sterujące: zasobnik, skróty, menu. Nigdy niewidoczne.
        let ctrl = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("NakladkaCtrl"),
            w!("Nakładka"),
            WS_OVERLAPPED,
            0, 0, 0, 0,
            None, None, Some(hinst), None,
        )
        .expect("okno sterujące");
        let overlay = CreateWindowExW(
            ex_style(false),
            w!("NakladkaOverlay"),
            w!("Nakładka"),
            WS_POPUP,
            0, 0, 1, 1,
            None, None, Some(hinst), None,
        )
        .expect("okno nakładki");

        let (cfg, existed) = Config::load();
        let app_box = Box::new(App {
            cfg,
            ctrl,
            overlay,
            src: None,
            surface: None,
            prev_fg: HWND::default(),
            tray: Tray::new(ctrl, tray::make_icon(), APP_NAME),
            wm_taskbar: RegisterWindowMessageW(w!("TaskbarCreated")),
        });
        APP.store(Box::into_raw(app_box), Relaxed);

        app().tray.add();
        let failed = register_hotkeys();

        if let Some(p) = app().cfg.image.clone() {
            if let Ok(img) = imageio::load(&p) {
                set_image(img, Some(p));
            }
        }
        if app().src.is_none() {
            // Nothing loaded yet: show a sample card so the overlay is visible immediately.
            app().cfg.visible = true;
            app().cfg.opacity = app().cfg.opacity.max(70);
            set_image(demo::image(&mods_label()), None);
        }
        update_tip();

        let m = mods_label();
        if !existed {
            app().cfg.save();
            balloon(
                "Nakładka działa w zasobniku",
                &format!("{m}+V wkleja obraz ze schowka, {m}+E włącza przesuwanie, {m}+↑/↓ zmienia krycie. Kliknij ikonę, żeby otworzyć menu."),
            );
        } else if !failed.is_empty() {
            balloon(
                "Niektóre skróty są zajęte",
                &format!("Inny program używa: {}. Zmień „skroty” w overlay.ini.", failed.join(", ")),
            );
        }

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

// ---------- okna ----------

fn ex_style(edit: bool) -> WINDOW_EX_STYLE {
    let base = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW;
    if edit {
        base | WS_EX_ACCEPTFILES
    } else {
        // Kliknięcia przechodzą do gry, okno nigdy nie zabiera fokusu.
        base | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE
    }
}

extern "system" fn ctrl_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if APP.load(Relaxed).is_null() {
            return DefWindowProcW(hwnd, msg, wp, lp);
        }
        match msg {
            WM_HOTKEY => hotkey(wp.0 as i32),
            WM_TRAY => match (lp.0 as u32) & 0xFFFF {
                WM_LBUTTONUP | WM_RBUTTONUP | WM_CONTEXTMENU => show_menu(),
                _ => {}
            },
            WM_TIMER if wp.0 == SAVE_TIMER => save_now(),
            WM_DISPLAYCHANGE => render(false),
            WM_DESTROY => PostQuitMessage(0),
            m if m == app().wm_taskbar && m != 0 => app().tray.add(), // Eksplorator został zrestartowany
            _ => return DefWindowProcW(hwnd, msg, wp, lp),
        }
        LRESULT(0)
    }
}

extern "system" fn overlay_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let edit = EDIT.load(Relaxed);
        match msg {
            // W trybie edycji całe okno działa jak pasek tytułu – Windows sam obsługuje przeciąganie.
            WM_NCHITTEST => return LRESULT(if edit { HTCAPTION as isize } else { HTTRANSPARENT as isize }),
            WM_MOUSEACTIVATE if !edit => return LRESULT(MA_NOACTIVATE as isize),
            WM_SETCURSOR if edit => {
                SetCursor(LoadCursorW(None, IDC_SIZEALL).ok());
                return LRESULT(1);
            }
            _ => {}
        }
        if APP.load(Relaxed).is_null() {
            return DefWindowProcW(hwnd, msg, wp, lp);
        }
        match msg {
            WM_EXITSIZEMOVE => {
                let mut r = RECT::default();
                let _ = GetWindowRect(hwnd, &mut r);
                app().cfg.pos = Some((r.left, r.top));
                save_later();
            }
            WM_MOUSEWHEEL => {
                let delta = ((wp.0 >> 16) & 0xFFFF) as u16 as i16;
                scale_by(if delta > 0 { 1.1 } else { 1.0 / 1.1 });
            }
            WM_KEYDOWN => edit_key(wp.0 as u16),
            WM_DROPFILES => {
                let drop = HDROP(wp.0 as _);
                let mut buf = [0u16; 1024];
                let n = DragQueryFileW(drop, 0, Some(&mut buf)) as usize;
                DragFinish(drop);
                if n > 0 {
                    open_path(PathBuf::from(String::from_utf16_lossy(&buf[..n])));
                }
            }
            WM_NCRBUTTONUP => show_menu(),
            _ => return DefWindowProcW(hwnd, msg, wp, lp),
        }
        LRESULT(0)
    }
}

// ---------- skróty ----------

fn modifiers() -> HOT_KEY_MODIFIERS {
    let mut m = HOT_KEY_MODIFIERS(0);
    for part in app().cfg.modifiers.split('+') {
        match part.trim() {
            "ctrl" | "control" => m |= MOD_CONTROL,
            "shift" => m |= MOD_SHIFT,
            "alt" => m |= MOD_ALT,
            "win" => m |= MOD_WIN,
            _ => {}
        }
    }
    if m.0 == 0 { MOD_CONTROL | MOD_SHIFT } else { m }
}

fn mods_label() -> String {
    let m = modifiers();
    let mut parts = vec![];
    if m.contains(MOD_CONTROL) {
        parts.push("Ctrl");
    }
    if m.contains(MOD_ALT) {
        parts.push("Alt");
    }
    if m.contains(MOD_SHIFT) {
        parts.push("Shift");
    }
    if m.contains(MOD_WIN) {
        parts.push("Win");
    }
    parts.join("+")
}

fn register_hotkeys() -> Vec<String> {
    let m = modifiers();
    let label = mods_label();
    let ctrl = app().ctrl;
    HOTKEYS
        .iter()
        .filter(|h| {
            let mm = if h.repeat { m } else { m | MOD_NOREPEAT };
            unsafe { RegisterHotKey(Some(ctrl), h.id, mm, h.vk) }.is_err()
        })
        .map(|h| format!("{label}+{}", h.key))
        .collect()
}

fn hotkey(id: i32) {
    match id {
        HK_TOGGLE => toggle_visible(),
        HK_EDIT => set_edit(!EDIT.load(Relaxed)),
        HK_OP_UP => change_opacity(10),
        HK_OP_DOWN => change_opacity(-10),
        HK_BIGGER => scale_by(1.1),
        HK_SMALLER => scale_by(1.0 / 1.1),
        HK_PREV => step_image(-1),
        HK_NEXT => step_image(1),
        HK_PASTE => paste(),
        HK_EDIT_OFF => set_edit(false),
        _ => {}
    }
}

/// Klawisze, gdy nakładka ma fokus (tylko w trybie edycji).
fn edit_key(vk: u16) {
    let down = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) } < 0;
    let step = if down(VK_SHIFT) { 10 } else { 1 };
    match VIRTUAL_KEY(vk) {
        VK_LEFT => nudge(-step, 0),
        VK_RIGHT => nudge(step, 0),
        VK_UP => nudge(0, -step),
        VK_DOWN => nudge(0, step),
        VK_OEM_PLUS | VK_ADD => scale_by(1.02),
        VK_OEM_MINUS | VK_SUBTRACT => scale_by(1.0 / 1.02),
        _ if vk == b'V' as u16 && down(VK_CONTROL) => paste(),
        _ if vk == b'O' as u16 && down(VK_CONTROL) => open_dialog(),
        _ => {}
    }
}

// ---------- rysowanie ----------

fn monitor_at(x: i32, y: i32) -> RECT {
    unsafe {
        let hm = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(hm, &mut mi);
        mi.rcMonitor
    }
}

/// Punkt, wg którego wybieramy monitor: środek nakładki albo kursor.
fn anchor_point() -> (i32, i32) {
    let a = app();
    let (w, h) = a.surface.as_ref().map_or((0, 0), |s| (s.w, s.h));
    match a.cfg.pos {
        Some((x, y)) => (x + w / 2, y + h / 2),
        None => {
            let mut p = POINT::default();
            unsafe {
                let _ = GetCursorPos(&mut p);
            }
            (p.x, p.y)
        }
    }
}

/// Liczy rozmiar i pozycję, buduje bitmapę i wyświetla. `keep_center` – skalowanie wokół środka.
fn render(keep_center: bool) {
    let a = app();
    let Some(src) = a.src.as_ref() else {
        a.surface = None;
        unsafe {
            let _ = ShowWindow(a.overlay, SW_HIDE);
        }
        return;
    };
    let (old_w, old_h) = a.surface.as_ref().map_or((0, 0), |s| (s.w, s.h));
    let (ax, ay) = anchor_point();
    let mon = monitor_at(ax, ay);
    let (mw, mh) = (mon.right - mon.left, mon.bottom - mon.top);
    let bw = ((mw as f32 * a.cfg.scale) as u32).max(16);
    let bh = ((mh as f32 * a.cfg.scale) as u32).max(16);
    let (w, h) = imageio::fit(src.width(), src.height(), bw, bh);
    let (wi, hi) = (w as i32, h as i32);

    let (x, y) = match a.cfg.pos {
        None => (mon.left + (mw - wi) / 2, mon.top + (mh - hi) / 2),
        Some((x, y)) if keep_center && old_w > 0 => (x + old_w / 2 - wi / 2, y + old_h / 2 - hi / 2),
        Some(p) => p,
    };
    // Zawsze zostaw kawałek nakładki na ekranie, żeby dało się ją złapać.
    let (vx, vy, vw, vh) = unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    };
    let x = x.clamp(vx - wi + 40, vx + vw - 40);
    let y = y.clamp(vy - hi + 40, vy + vh - 40);
    a.cfg.pos = Some((x, y));

    a.surface = None; // zwolnij starą bitmapę przed alokacją nowej
    a.surface = Surface::new(src, w, h, EDIT.load(Relaxed));
    present();
}

fn present() {
    let a = app();
    if let (Some(s), Some((x, y))) = (a.surface.as_ref(), a.cfg.pos) {
        s.present(a.overlay, x, y, a.cfg.opacity);
    }
}

fn apply_visibility() {
    let a = app();
    unsafe {
        if a.cfg.visible && a.surface.is_some() {
            let _ = ShowWindow(a.overlay, SW_SHOWNOACTIVATE);
            let _ = SetWindowPos(a.overlay, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        } else {
            let _ = ShowWindow(a.overlay, SW_HIDE);
        }
    }
}

// ---------- akcje ----------

fn set_image(img: RgbaImage, path: Option<PathBuf>) {
    let (ax, ay) = anchor_point();
    let mon = monitor_at(ax, ay);
    let a = app();
    a.src = None;
    a.src = Some(imageio::cap(img, (mon.right - mon.left) as u32, (mon.bottom - mon.top) as u32));
    a.cfg.image = path;
    render(false);
    apply_visibility();
    update_tip();
    save_later();
}

fn open_path(p: PathBuf) {
    match imageio::load(&p) {
        Ok(img) => {
            app().cfg.visible = true;
            set_image(img, Some(p));
        }
        Err(e) => balloon("Nie można otworzyć obrazu", &format!("{}\n{e}", p.display())),
    }
}

fn paste() {
    match clipboard::read(app().ctrl) {
        Ok(Clip::File(p)) => open_path(p),
        Ok(Clip::Image(img)) => {
            app().cfg.visible = true;
            set_image(img, None);
            // Zapis kopii, żeby obraz wrócił po ponownym uruchomieniu.
            let path = config::exe_dir().join("schowek.png");
            if app().src.as_ref().is_some_and(|s| s.save(&path).is_ok()) {
                app().cfg.image = Some(path);
                save_later();
            }
        }
        Err(e) => balloon("Schowek", &e),
    }
}

fn open_dialog() {
    let (owner, start_dir) = {
        let a = app();
        (a.ctrl, a.cfg.image.as_ref().and_then(|p| p.parent().map(|d| d.to_path_buf())))
    };
    let filter: Vec<u16> = "Obrazy (png, jpg, webp, gif, bmp)|*.png;*.jpg;*.jpeg;*.webp;*.gif;*.bmp|Wszystkie pliki|*.*||"
        .encode_utf16()
        .map(|c| if c == '|' as u16 { 0 } else { c })
        .collect();
    let dir = wide(&start_dir.map(|d| d.display().to_string()).unwrap_or_default());
    let title = wide("Wybierz obraz na nakładkę");
    let mut buf = [0u16; 1024];
    let mut ofn = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: PWSTR(buf.as_mut_ptr()),
        nMaxFile: buf.len() as u32,
        lpstrInitialDir: PCWSTR(dir.as_ptr()),
        lpstrTitle: PCWSTR(title.as_ptr()),
        Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        ..Default::default()
    };
    unsafe {
        let _ = SetForegroundWindow(owner);
        if GetOpenFileNameW(&mut ofn).as_bool() {
            let n = buf.iter().position(|&c| c == 0).unwrap_or(0);
            open_path(PathBuf::from(String::from_utf16_lossy(&buf[..n])));
        }
    }
}

fn step_image(step: i32) {
    let Some(cur) = app().cfg.image.clone() else { return };
    match imageio::sibling(&cur, step) {
        Some(p) => open_path(p),
        None => balloon("Brak innych obrazów", "Wrzuć kilka obrazów do jednego folderu, żeby przełączać je strzałkami."),
    }
}

fn no_image_hint() {
    let m = mods_label();
    balloon("Brak obrazu", &format!("Skopiuj obrazek i naciśnij {m}+V albo wybierz „Otwórz obraz…” z menu."));
}

fn toggle_visible() {
    if app().src.is_none() {
        return no_image_hint();
    }
    let a = app();
    a.cfg.visible = !a.cfg.visible;
    if !a.cfg.visible && EDIT.load(Relaxed) {
        set_edit(false);
    }
    apply_visibility();
    update_tip();
    save_later();
}

fn set_edit(on: bool) {
    if on && app().src.is_none() {
        return no_image_hint();
    }
    if EDIT.load(Relaxed) == on {
        return;
    }
    EDIT.store(on, Relaxed);
    let overlay = app().overlay;
    unsafe {
        SetWindowLongPtrW(overlay, GWL_EXSTYLE, ex_style(on).0 as isize);
        if on {
            app().cfg.visible = true;
            app().prev_fg = GetForegroundWindow();
        }
        render(false); // ramka trybu edycji
        apply_visibility();
        if on {
            let _ = SetForegroundWindow(overlay);
            let _ = SetFocus(Some(overlay));
        } else {
            let prev = app().prev_fg;
            if !prev.is_invalid() && IsWindow(Some(prev)).as_bool() {
                let _ = SetForegroundWindow(prev); // oddaj fokus grze
            }
            save_now();
        }
    }
    update_tip();
}

fn change_opacity(delta: i32) {
    let a = app();
    a.cfg.opacity = (a.cfg.opacity as i32 + delta).clamp(10, 100) as u32;
    present();
    update_tip();
    save_later();
}

fn set_opacity(pct: u32) {
    app().cfg.opacity = pct.clamp(10, 100);
    present();
    update_tip();
    save_later();
}

fn scale_by(factor: f32) {
    if app().src.is_none() {
        return;
    }
    let a = app();
    a.cfg.scale = (a.cfg.scale * factor).clamp(0.05, 1.0);
    render(true);
    save_later();
}

fn nudge(dx: i32, dy: i32) {
    if let Some((x, y)) = app().cfg.pos {
        app().cfg.pos = Some((x + dx, y + dy));
        present();
        save_later();
    }
}

// ---------- zasobnik i menu ----------

fn balloon(title: &str, text: &str) {
    app().tray.balloon(title, text);
}

fn update_tip() {
    let a = app();
    let tip = if a.src.is_none() {
        format!("{APP_NAME} – brak obrazu")
    } else {
        let state = if EDIT.load(Relaxed) {
            " · edycja"
        } else if !a.cfg.visible {
            " · ukryta"
        } else {
            ""
        };
        format!("{APP_NAME} – krycie {}%{state}", a.cfg.opacity)
    };
    a.tray.set_tip(&tip);
}

fn add_item(menu: HMENU, id: usize, text: &str, checked: bool, enabled: bool) {
    let t = wide(text);
    let mut flags = MF_STRING;
    if checked {
        flags |= MF_CHECKED;
    }
    if !enabled {
        flags |= MF_GRAYED;
    }
    unsafe {
        let _ = AppendMenuW(menu, flags, id, PCWSTR(t.as_ptr()));
    }
}

fn show_menu() {
    let (ctrl, visible, edit, opacity, has_img, has_path) = {
        let a = app();
        (a.ctrl, a.cfg.visible, EDIT.load(Relaxed), a.cfg.opacity, a.src.is_some(), a.cfg.image.is_some())
    };
    let m = mods_label();
    let cmd = unsafe {
        let (Ok(menu), Ok(sub)) = (CreatePopupMenu(), CreatePopupMenu()) else { return };
        for v in (10..=100).step_by(10) {
            add_item(sub, ID_OPACITY + v as usize, &format!("{v}%"), v == opacity, true);
        }
        add_item(menu, ID_OPEN, "Otwórz obraz…", false, true);
        add_item(menu, ID_PASTE, &format!("Wklej ze schowka\t{m}+V"), false, true);
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        add_item(menu, ID_TOGGLE, &format!("Pokaż nakładkę\t{m}+O"), visible && has_img, has_img);
        add_item(menu, ID_EDIT, &format!("Tryb edycji\t{m}+E"), edit, has_img);
        let label = wide(&format!("Krycie ({opacity}%)"));
        let _ = AppendMenuW(menu, MF_POPUP, sub.0 as usize, PCWSTR(label.as_ptr()));
        add_item(menu, ID_PREV, &format!("Poprzedni obraz\t{m}+←"), false, has_path);
        add_item(menu, ID_NEXT, &format!("Następny obraz\t{m}+→"), false, has_path);
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        add_item(menu, ID_HELP, "Skróty klawiszowe…", false, true);
        add_item(menu, ID_EXIT, "Zakończ", false, true);

        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(ctrl); // inaczej menu nie znika po kliknięciu obok
        let cmd = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY, pt.x, pt.y, None, ctrl, None).0;
        let _ = PostMessageW(Some(ctrl), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu); // niszczy też podmenu
        cmd as usize
    };
    match cmd {
        ID_OPEN => open_dialog(),
        ID_PASTE => paste(),
        ID_TOGGLE => toggle_visible(),
        ID_EDIT => set_edit(!edit),
        ID_PREV => step_image(-1),
        ID_NEXT => step_image(1),
        ID_HELP => show_help(),
        ID_EXIT => quit(),
        c if (ID_OPACITY + 10..=ID_OPACITY + 100).contains(&c) => set_opacity((c - ID_OPACITY) as u32),
        _ => {}
    }
}

fn show_help() {
    let m = mods_label();
    let mut text = String::from("Skróty globalne (działają w grze):\n\n");
    for h in HOTKEYS {
        text += &format!("{m}+{}\t{}\n", h.key, h.what);
    }
    text += &format!("\nW trybie edycji:\n\n\
        przeciągnij myszą\tprzesuń\n\
        kółko myszy\tpowiększ / pomniejsz\n\
        strzałki\tprzesuń o 1 px (z Shift o 10 px)\n\
        + / -\tdokładne skalowanie\n\
        Ctrl+V, Ctrl+O\twklej / otwórz obraz\n\
        przeciągnij plik\totwórz obraz\n\
        {m}+X lub {m}+E\tkoniec edycji\n\n\
        Modyfikatory skrótów zmienisz w overlay.ini (klucz „skroty”).\n\
        Gra musi działać w trybie okna bez ramki – nad pełnym ekranem\n\
        (exclusive fullscreen) żadna nakładka się nie wyświetli.");
    let t = wide(&text);
    unsafe {
        MessageBoxW(None, PCWSTR(t.as_ptr()), w!("Nakładka – skróty"), MB_OK | MB_ICONINFORMATION);
    }
}

fn save_later() {
    unsafe {
        SetTimer(Some(app().ctrl), SAVE_TIMER, 800, None);
    }
}

fn save_now() {
    unsafe {
        let _ = KillTimer(Some(app().ctrl), SAVE_TIMER);
    }
    app().cfg.save();
}

fn quit() {
    save_now();
    let a = app();
    a.tray.remove();
    unsafe {
        for h in HOTKEYS {
            let _ = UnregisterHotKey(Some(a.ctrl), h.id);
        }
        let _ = DestroyWindow(a.overlay);
        let _ = DestroyWindow(a.ctrl);
    }
}
