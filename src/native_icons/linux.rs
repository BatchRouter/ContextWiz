//! Resolve a desktop entry's Icon value on demand, without scanning a theme
//! tree or watching the filesystem. Missing artwork keeps the row's glyph.
use std::{
    env, fs,
    io::Read,
    path::{Path, PathBuf},
};

use egui::ColorImage;
use resvg::{tiny_skia, usvg};

pub(super) fn load(program: &Path) -> Option<ColorImage> {
    if program.is_absolute()
        && matches!(
            program.extension().and_then(|ext| ext.to_str()),
            Some("png" | "svg")
        )
    {
        return decode(program);
    }
    let name = program.file_name()?.to_str()?;
    let name = name
        .strip_suffix(".png")
        .or_else(|| name.strip_suffix(".svg"))
        .unwrap_or(name);
    let dirs = crate::linux::data_dirs();
    let theme = current_theme();
    let path = find(name, &dirs, theme.as_deref())?;
    decode(&path)
}

fn current_theme() -> Option<String> {
    let config = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .or_else(|| env::var_os("HOME").map(|dir| PathBuf::from(dir).join(".config")))?;
    for (file, key) in [
        ("gtk-4.0/settings.ini", "gtk-icon-theme-name"),
        ("gtk-3.0/settings.ini", "gtk-icon-theme-name"),
        ("kdeglobals", "Theme"),
    ] {
        let Some(bytes) = read(&config.join(file), 256 * 1024) else {
            continue;
        };
        let text = String::from_utf8_lossy(&bytes);
        let mut icons = file != "kdeglobals";
        for line in text.lines().map(str::trim) {
            if line.starts_with('[') && file == "kdeglobals" {
                icons = line == "[Icons]";
            }
            if icons
                && let Some((setting, value)) = line.split_once('=')
                && setting.trim() == key
            {
                let theme = value.trim().trim_matches('"');
                if Path::new(theme).file_name() == Some(theme.as_ref()) {
                    return Some(theme.to_owned());
                }
            }
        }
    }
    None
}

fn find(name: &str, data: &[PathBuf], theme: Option<&str>) -> Option<PathBuf> {
    let mut roots = Vec::new();
    if let Some(home) = env::var_os("HOME") {
        roots.push(PathBuf::from(home).join(".icons"));
    }
    roots.extend(data.iter().map(|dir| dir.join("icons")));
    roots.retain(|dir| dir.is_absolute() && dir.is_dir());
    // Theme and hicolor application directories, followed by common system
    // icon packs for desktops without a local settings file.
    for theme in theme.into_iter().chain(["hicolor", "Adwaita", "breeze"]) {
        for base in &roots {
            let root = base.join(theme);
            if !root.is_dir() {
                continue;
            }
            for kind in ["apps", "actions", "mimetypes", "places"] {
                for size in [
                    "32x32", "scalable", "48x48", "24x24", "64x64", "22x22", "16x16", "128x128",
                    "256x256", "512x512", "32", "48", "22",
                ] {
                    for ext in ["png", "svg"] {
                        let file = format!("{name}.{ext}");
                        let path = if size.contains('x') || size == "scalable" {
                            root.join(size).join(kind).join(file)
                        } else {
                            root.join(kind).join(size).join(file)
                        };
                        if path.is_file() {
                            return Some(path);
                        }
                    }
                }
            }
        }
    }
    for dir in data {
        for folder in ["pixmaps", "icons"] {
            for ext in ["png", "svg"] {
                let path = dir.join(folder).join(format!("{name}.{ext}"));
                if path.is_file() {
                    return Some(path);
                }
            }
        }
    }
    None
}

fn read(path: &Path, limit: u64) -> Option<Vec<u8>> {
    let info = fs::metadata(path).ok()?;
    if !info.is_file() || info.len() > limit {
        return None;
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() as u64 <= limit).then_some(bytes)
}

fn decode(path: &Path) -> Option<ColorImage> {
    let data = read(path, 2 * 1024 * 1024)?;
    if path.extension()? == "png" {
        return super::png(&data);
    }
    // Do not load referenced files or embedded images from SVG artwork.
    let opts = usvg::Options {
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_data: Box::new(|_, _, _| None),
            resolve_string: Box::new(|_, _| None),
        },
        ..Default::default()
    };
    let tree = usvg::Tree::from_str(std::str::from_utf8(&data).ok()?, &opts).ok()?;
    let mut pixmap = tiny_skia::Pixmap::new(32, 32)?;
    let size = tree.size();
    let scale = 32.0 / size.width().max(size.height());
    let transform = tiny_skia::Transform::from_scale(scale, scale).post_translate(
        (32.0 - size.width() * scale) / 2.0,
        (32.0 - size.height() * scale) / 2.0,
    );
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    Some(ColorImage::from_rgba_premultiplied([32, 32], pixmap.data()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_and_decodes_icons_with_fallback_for_bad_artwork() {
        let home = env::temp_dir().join(format!("contextwiz-theme-{}", std::process::id()));
        let dir = home.join("icons/hicolor/scalable/apps");
        fs::create_dir_all(&dir).unwrap();
        let svg = dir.join("org.example.Test.svg");
        fs::write(&svg, r#"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64"><circle cx="32" cy="32" r="20" fill="red"/></svg>"#).unwrap();
        assert_eq!(
            find(
                "org.example.Test",
                std::slice::from_ref(&home),
                Some("missing")
            ),
            Some(svg.clone())
        );
        let image = load(&svg).unwrap();
        assert_eq!(image.size, [32, 32]);
        assert_eq!(image[(16, 16)], egui::Color32::RED);
        assert_eq!(image[(0, 0)], egui::Color32::TRANSPARENT);
        fs::write(&svg, "invalid").unwrap();
        assert!(load(&svg).is_none());
        let png = dir.join("demo.png");
        image::RgbaImage::from_pixel(16, 16, image::Rgba([255, 0, 0, 255]))
            .save(&png)
            .unwrap();
        assert_eq!(load(&png).unwrap()[(16, 16)], egui::Color32::RED);
        fs::remove_dir_all(&home).unwrap();
    }
}
