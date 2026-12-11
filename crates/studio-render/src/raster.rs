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
