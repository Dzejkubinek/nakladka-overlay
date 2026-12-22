//! Ustawienia w prostym pliku `overlay.ini` obok `.exe` (klucz=wartość).

use std::fs;
use std::path::PathBuf;

pub struct Config {
    pub image: Option<PathBuf>,
    /// Lewy górny róg nakładki; `None` = wyśrodkuj przy pierwszym rysowaniu.
    pub pos: Option<(i32, i32)>,
    /// Ułamek rozmiaru monitora, w który wpasowujemy obraz (0.05–1.0).
    pub scale: f32,
    /// Krycie w procentach (10–100).
    pub opacity: u32,
    pub visible: bool,
    /// Modyfikatory skrótów, np. "ctrl+shift" albo "alt+shift".
    pub modifiers: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            image: None,
            pos: None,
            scale: 0.5,
            opacity: 50,
            visible: true,
            modifiers: "ctrl+shift".into(),
        }
    }
}

pub fn exe_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}

fn path() -> PathBuf {
    exe_dir().join("overlay.ini")
}

impl Config {
    /// Zwraca ustawienia i informację, czy plik już istniał (pierwsze uruchomienie = false).
    pub fn load() -> (Self, bool) {
        let mut c = Self::default();
        let Ok(text) = fs::read_to_string(path()) else {
            return (c, false);
        };
        let (mut x, mut y) = (None, None);
        // Notatnik i PowerShell potrafią zapisać UTF-8 z BOM – bez tego pierwszy klucz by się nie rozpoznał.
        for line in text.trim_start_matches('\u{feff}').lines() {
            let line = line.trim();
            if line.starts_with('#') {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else { continue };
            let v = v.trim();
            match k.trim() {
                "obraz" if !v.is_empty() => c.image = Some(PathBuf::from(v)),
                "x" => x = v.parse().ok(),
                "y" => y = v.parse().ok(),
                "skala" => c.scale = v.parse().unwrap_or(c.scale),
                "krycie" => c.opacity = v.parse().unwrap_or(c.opacity),
                "widoczny" => c.visible = v != "0",
                "skroty" if !v.is_empty() => c.modifiers = v.to_lowercase(),
                _ => {}
            }
        }
        if let (Some(x), Some(y)) = (x, y) {
            c.pos = Some((x, y));
        }
        c.scale = c.scale.clamp(0.05, 1.0);
        c.opacity = c.opacity.clamp(10, 100);
        (c, true)
    }

    pub fn save(&self) {
        let mut s = String::from("# Nakładka – ustawienia (można edytować ręcznie, gdy program jest zamknięty)\n");
        s += &format!(
            "obraz={}\n",
            self.image.as_ref().map(|p| p.display().to_string()).unwrap_or_default()
        );
        if let Some((x, y)) = self.pos {
            s += &format!("x={x}\ny={y}\n");
        }
        s += &format!("skala={:.3}\n", self.scale);
        s += &format!("krycie={}\n", self.opacity);
        s += &format!("widoczny={}\n", self.visible as u8);
        s += "# Modyfikatory skrótów: ctrl, shift, alt, win (np. ctrl+shift, alt+shift)\n";
        s += &format!("skroty={}\n", self.modifiers);
        let _ = fs::write(path(), s);
    }
}
