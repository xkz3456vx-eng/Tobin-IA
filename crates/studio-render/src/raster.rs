//! SVG → RGBA with resvg. Fonts are embedded: rendering is deterministic and offline.
use resvg::{tiny_skia, usvg};
use std::sync::{Arc, OnceLock};
use studio_core::{Result, StudioError};

pub const SPACE_GROTESK_BOLD: &[u8] = include_bytes!("../../../assets/fonts/SpaceGrotesk-Bold.ttf");
pub const INTER_REGULAR: &[u8] = include_bytes!("../../../assets/fonts/Inter-Regular.otf");

fn options() -> &'static usvg::Options<'static> {
    static OPT: OnceLock<usvg::Options<'static>> = OnceLock::new();
    OPT.get_or_init(|| {
        let mut db = usvg::fontdb::Database::new();
        db.load_font_data(SPACE_GROTESK_BOLD.to_vec());
        db.load_font_data(INTER_REGULAR.to_vec());
        usvg::Options {
            font_family: "Inter".into(),
            fontdb: Arc::new(db),
            // Only embedded data: images; a logo SVG must not pull files from disk or elsewhere.
            image_href_resolver: usvg::ImageHrefResolver {
                resolve_string: Box::new(|_, _| None),
                ..Default::default()
            },
            ..Default::default()
        }
    })
}

/// Renders an SVG document to straight RGBA pixels of `w`×`h` (the SVG is scaled to fit).
pub fn render(svg: &str, w: u32, h: u32) -> Result<Vec<u8>> {
    let tree =
        usvg::Tree::from_str(svg, options()).map_err(|e| StudioError::Render(e.to_string()))?;
    let mut pixmap = tiny_skia::Pixmap::new(w, h)
        .ok_or_else(|| StudioError::Render("taille d'image invalide".into()))?;
    let size = tree.size();
    let ts = tiny_skia::Transform::from_scale(w as f32 / size.width(), h as f32 / size.height());
    resvg::render(&tree, ts, &mut pixmap.as_mut());
    // Demultiply: frames are opaque, but thumbnails or icons may not be.
    Ok(pixmap
        .pixels()
        .iter()
        .flat_map(|p| {
            let c = p.demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        })
        .collect())
}

/// Renders an SVG at its own size and writes a PNG.
pub fn render_png(svg: &str, path: &std::path::Path) -> Result<()> {
    let tree =
        usvg::Tree::from_str(svg, options()).map_err(|e| StudioError::Render(e.to_string()))?;
    let size = tree.size().to_int_size();
    let mut pixmap = tiny_skia::Pixmap::new(size.width(), size.height())
        .ok_or_else(|| StudioError::Render("taille invalide".into()))?;
    resvg::render(&tree, tiny_skia::Transform::default(), &mut pixmap.as_mut());
    pixmap
        .save_png(path)
        .map_err(|e| StudioError::Render(e.to_string()))
}

#[cfg(test)]
mod tests {
    #[test]
    fn external_image_links_are_ignored() {
        let png = std::env::temp_dir().join(format!("tobin-href-{}.png", std::process::id()));
        let mut p = super::tiny_skia::Pixmap::new(4, 4).unwrap();
        p.fill(super::tiny_skia::Color::WHITE);
        p.save_png(&png).unwrap();
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="4" height="4"><image width="4" height="4" xlink:href="{}"/></svg>"#,
            png.display()
        );
        let rgba = super::render(&svg, 4, 4).unwrap();
        assert!(rgba.iter().all(|&b| b == 0), "a file on disk was drawn");
        let _ = std::fs::remove_file(png);
    }

    #[test]
    fn imported_png_logo_is_drawn_through_the_safe_resolver() {
        let png = std::env::temp_dir().join(format!("tobin-logo-{}.png", std::process::id()));
        let mut p = super::tiny_skia::Pixmap::new(8, 4).unwrap();
        p.fill(super::tiny_skia::Color::from_rgba8(255, 0, 0, 255));
        p.save_png(&png).unwrap();
        let brand = studio_core::config::Brand {
            logo_svg: png.display().to_string(),
            ..Default::default()
        };
        let svg = brand.logo().unwrap();
        assert!(svg.contains(r#"viewBox="0 0 8 4""#) && svg.contains("data:image/png;base64,"));
        let marks = crate::rig::Marks::from_brand(&brand).unwrap();
        let doc = crate::scene::logo_document(&marks.logo_href, 64);
        let rgba = super::render(&doc, 64, 64).unwrap();
        let centre = &rgba[(32 * 64 + 32) * 4..][..4];
        assert_eq!(centre, [255, 0, 0, 255], "the imported logo was not drawn");
        std::fs::write(&png, b"not an image").unwrap();
        assert!(brand.logo().is_err(), "neither SVG, PNG nor JPEG");
        let _ = std::fs::remove_file(png);
    }
}
