//! Wczytywanie obrazów z dysku i nawigacja po folderze.

use image::RgbaImage;
use image::imageops::{self, FilterType};
use std::path::{Path, PathBuf};

pub const EXTS: &[&str] = &["png", "jpg", "jpeg", "webp", "gif", "bmp"];

pub fn is_image(p: &Path) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXTS.contains(&e.to_ascii_lowercase().as_str()))
}

pub fn load(path: &Path) -> Result<RgbaImage, String> {
    let img = image::ImageReader::open(path)
        .map_err(|e| e.to_string())?
        .with_guessed_format()
        .map_err(|e| e.to_string())?
        .decode()
        .map_err(|e| e.to_string())?;
    Ok(img.into_rgba8())
}

/// Wymiary obrazu `sw×sh` wpasowanego w ramkę `bw×bh` z zachowaniem proporcji.
pub fn fit(sw: u32, sh: u32, bw: u32, bh: u32) -> (u32, u32) {
    let k = (bw as f32 / sw as f32).min(bh as f32 / sh as f32);
    (
        ((sw as f32 * k).round() as u32).max(1),
        ((sh as f32 * k).round() as u32).max(1),
    )
}

/// Zmniejsza zbyt duży obraz do rozmiaru ekranu, żeby nie trzymać w pamięci np. 4K.
pub fn cap(img: RgbaImage, max_w: u32, max_h: u32) -> RgbaImage {
    if img.width() <= max_w && img.height() <= max_h {
        return img;
    }
    let (w, h) = fit(img.width(), img.height(), max_w, max_h);
    imageops::resize(&img, w, h, FilterType::Triangle)
}

/// Następny (`step` = 1) lub poprzedni (`step` = -1) obraz w tym samym folderze.
pub fn sibling(current: &Path, step: i32) -> Option<PathBuf> {
    let dir = current.parent()?;
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_file() && is_image(p))
        .collect();
    if files.len() < 2 {
        return None;
    }
    files.sort_by_key(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()));
    let idx = files.iter().position(|p| p == current).unwrap_or(0) as i32;
    let n = files.len() as i32;
    Some(files.swap_remove((idx + step).rem_euclid(n) as usize))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_keeps_aspect() {
        assert_eq!(fit(800, 600, 400, 400), (400, 300));
        assert_eq!(fit(100, 200, 1000, 1000), (500, 1000)); // powiększa małe obrazy
    }

    #[test]
    fn sibling_wraps_around() {
        let dir = std::env::temp_dir().join(format!("nakladka-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for n in ["b.png", "a.jpg", "c.webp", "notatka.txt"] {
            std::fs::write(dir.join(n), b"x").unwrap();
        }
        let a = dir.join("a.jpg");
        assert_eq!(sibling(&a, 1).unwrap(), dir.join("b.png"));
        assert_eq!(sibling(&a, -1).unwrap(), dir.join("c.webp"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
