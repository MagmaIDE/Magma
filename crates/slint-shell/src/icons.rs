//! Central icon rendering: named assets → tinted rasters.
//!
//! The bundled masters (`icons_assets::ASSETS`, 24×24 SVG, no baked-in
//! colors) are parsed once per name and rasterized once per
//! (asset, pixel-size, tint) combination. The tint replaces RGB and keeps
//! the raster's alpha, which is why the file-mark cutout rule in
//! `docs/design/icons.md` matters: punched detail stays visible under any
//! theme color.
//!
//! Caches are thread-local: `slint::Image` and the parsed tree graph are
//! main-thread values, and the shell renders on one thread.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;

use kernel::icons::IconKind;
use kernel::state::Editor;
use slint::{ComponentHandle, SharedPixelBuffer};

thread_local! {
    /// SVG files from external (VS Code manifest) packs, decoded once.
    static FILE_IMAGES: RefCell<HashMap<String, slint::Image>> =
        RefCell::new(HashMap::new());
}

thread_local! {
    /// Parse cost paid once per asset name.  A failed parse caches `None`
    /// so a broken asset is one failed lookup, not one failure per frame.
    static PARSED: RefCell<HashMap<String, Option<resvg::usvg::Tree>>> =
        RefCell::new(HashMap::new());
    /// Finished rasters keyed by (asset, physical px, tint).  Bounded: a
    /// full redecorate across themes stays well under the cap, and clear
    /// is cheap because the parse cache (the expensive half) is untouched.
    static RENDERED: RefCell<HashMap<RenderKey, slint::Image>> =
        RefCell::new(HashMap::new());
}

const RENDER_CACHE_CAP: usize = 2048;

#[derive(PartialEq, Eq, Hash, Clone)]
struct RenderKey {
    name: String,
    px: u32,
    /// None = render the asset's own colors.
    tint: Option<[u8; 3]>,
}

/// Rasterize a named asset at `px` physical pixels tinted with `tint`.
/// Returns an empty image for unknown names so a stale pack entry degrades
/// to "no icon" instead of a panic.
pub fn image_for(name: &str, px: u32, tint: [u8; 3]) -> slint::Image {
    image_inner(name, px, Some(tint))
}

/// Render a brand asset in its own colors — no theme tinting, identical on
/// dark and light themes.
pub fn image_brand(name: &str, px: u32) -> slint::Image {
    image_inner(name, px, None)
}

fn image_inner(name: &str, px: u32, tint: Option<[u8; 3]>) -> slint::Image {
    let px = px.max(1);
    let key = RenderKey {
        name: name.to_string(),
        px,
        tint,
    };
    if let Some(img) = rendered_get(&key) {
        return img;
    }
    let img = match parsed_tree(name) {
        Some(tree) => rasterize(&tree, px, tint),
        None => slint::Image::default(),
    };
    rendered_put(key, img.clone());
    img
}

/// Whether a named asset exists in the bundled registry.
pub fn exists(name: &str) -> bool {
    kernel::icons::assets::lookup(name).is_some()
}

fn parsed_tree(name: &str) -> Option<resvg::usvg::Tree> {
    PARSED.with(|cache| {
        let mut map = cache.borrow_mut();
        if let Some(cached) = map.get(name) {
            return cached.clone();
        }
        let tree = kernel::icons::assets::lookup(name).and_then(|svg| {
            resvg::usvg::Tree::from_data(svg.as_bytes(), &resvg::usvg::Options::default()).ok()
        });
        map.insert(name.to_string(), tree.clone());
        tree
    })
}

/// `tint: None` renders the asset's own colors (brand marks).
fn rasterize(tree: &resvg::usvg::Tree, px: u32, tint: Option<[u8; 3]>) -> slint::Image {
    let size = tree.size();
    let scale = px as f32 / size.width();
    let mut pixmap = match resvg::tiny_skia::Pixmap::new(px, px) {
        Some(p) => p,
        None => return slint::Image::default(),
    };
    resvg::render(
        tree,
        resvg::tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    // resvg's buffer is premultiplied; un-premultiply per pixel.  A tint
    // pass replaces RGB with the theme color and carries alpha over, so
    // cutout detail survives; brand marks keep their own RGB.
    let pixels: Vec<u8> = pixmap
        .pixels()
        .iter()
        .flat_map(|p| {
            let a = p.demultiply();
            match tint {
                Some(t) => [t[0], t[1], t[2], a.alpha()],
                None => [a.red(), a.green(), a.blue(), a.alpha()],
            }
        })
        .collect();
    let buffer = SharedPixelBuffer::clone_from_slice(&pixels, px, px);
    slint::Image::from_rgba8(buffer)
}

fn rendered_get(key: &RenderKey) -> Option<slint::Image> {
    RENDERED.with(|cache| cache.borrow().get(key).cloned())
}

fn rendered_put(key: RenderKey, img: slint::Image) {
    RENDERED.with(|cache| {
        let mut map = cache.borrow_mut();
        if map.len() >= RENDER_CACHE_CAP {
            map.clear();
        }
        map.insert(key, img);
    });
}

/// Physical pixels for a logical icon size under the window's scale.
pub fn physical_px(logical: f32, scale: f32) -> u32 {
    ((logical * scale).round() as u32).max(1)
}

fn color_rgb(c: slint::Color) -> [u8; 3] {
    [c.red(), c.green(), c.blue()]
}

fn bind_resolve(
    scale: impl Fn() -> f32 + 'static,
) -> impl FnMut(slint::SharedString, f32, slint::Color, bool) -> slint::Image {
    move |name: slint::SharedString, size: f32, tint: slint::Color, brand: bool| {
        let px = physical_px(size, scale());
        if brand {
            image_brand(&name, px)
        } else {
            image_for(&name, px, color_rgb(tint))
        }
    }
}

/// Bind the `Icons.resolve` global for the editor window.
pub fn install(app: &crate::AppWindow) {
    let weak = app.as_weak();
    app.global::<crate::Icons>()
        .on_resolve(bind_resolve(move || {
            weak.upgrade()
                .map(|w| w.window().scale_factor())
                .unwrap_or(1.0) as f32
        }));
}

/// Bind the `Icons.resolve` global for the welcome window.
pub fn install_welcome(app: &crate::WelcomeWindow) {
    let weak = app.as_weak();
    app.global::<crate::Icons>()
        .on_resolve(bind_resolve(move || {
            weak.upgrade()
                .map(|w| w.window().scale_factor())
                .unwrap_or(1.0) as f32
        }));
}

/// Bind the `Icons.resolve` global for the standalone settings window.
pub fn install_settings(app: &crate::SettingsWindow) {
    let weak = app.as_weak();
    app.global::<crate::Icons>()
        .on_resolve(bind_resolve(move || {
            weak.upgrade()
                .map(|w| w.window().scale_factor())
                .unwrap_or(1.0) as f32
        }));
}

/// Resolve a semantic color key against the theme (with kernel fallbacks).
pub fn fallback_color(ed: &Editor, key: &str) -> slint::Color {
    let (r, g, b) = ed.theme_color(key);
    slint::Color::from_rgb_u8(r, g, b)
}

/// Resolve an `IconKind` for a model row: `(glyph, color, svg-path, image)`.
/// Assets rasterize through the cache; glyphs keep the icon-font path for
/// external packs; file SVGs decode once and stay cached.
pub fn resolve(
    ed: &Editor,
    kind: &IconKind,
    px: u32,
) -> (String, slint::Color, String, slint::Image) {
    match kind {
        IconKind::Asset { name, color } => {
            let key = color.as_deref().unwrap_or("icon-muted");
            if key == "brand" {
                let img = image_brand(name, px);
                return (
                    String::new(),
                    fallback_color(ed, "icon-muted"),
                    name.clone(),
                    img,
                );
            }
            let (r, g, b) = ed.theme_color(key);
            let img = image_for(name, px, [r, g, b]);
            (
                String::new(),
                slint::Color::from_rgb_u8(r, g, b),
                name.clone(),
                img,
            )
        }
        IconKind::Glyph { glyph, color } => (
            glyph.to_string(),
            color
                .map(|(r, g, b)| slint::Color::from_rgb_u8(r, g, b))
                .unwrap_or_else(|| fallback_color(ed, "icon-primary")),
            String::new(),
            slint::Image::default(),
        ),
        IconKind::Svg { path } => {
            let key = path.to_string_lossy().into_owned();
            let img = FILE_IMAGES.with(|cache| {
                let mut map = cache.borrow_mut();
                if let Some(img) = map.get(&key) {
                    return img.clone();
                }
                let img =
                    slint::Image::load_from_path(Path::new(&key)).unwrap_or_default();
                if map.len() >= 512 {
                    map.clear();
                }
                map.insert(key.clone(), img.clone());
                img
            });
            (
                String::new(),
                fallback_color(ed, "icon-muted"),
                key,
                img,
            )
        }
    }
}

/// Every registry name, grouped for the icon gallery.
pub fn registry_groups() -> Vec<(&'static str, Vec<&'static str>)> {    let mut groups: Vec<(&'static str, Vec<&'static str>)> = Vec::new();
    for (id, _) in kernel::icons::assets::ASSETS {
        let (group, name) = match id.split_once('/') {
            Some(pair) => pair,
            None => continue,
        };
        match groups.iter_mut().find(|(g, _)| *g == group) {
            Some((_, names)) => names.push(name),
            None => groups.push((group, vec![name])),
        }
    }
    groups
}

#[cfg(test)]
mod tests {
    use super::*;


    fn rendered_pixel_count(img: &slint::Image) -> usize {
        let buffer = img.to_rgba8().unwrap();
        buffer
            .as_bytes()
            .chunks_exact(4)
            .filter(|px| px[3] > 0)
            .count()
    }

    #[test]
    fn known_assets_render_nonempty_tinted_pixels() {
        let img = image_for("file/doc", 32, [250, 179, 135]);
        let size = img.size();
        assert_eq!((size.width, size.height), (32, 32));
        assert!(rendered_pixel_count(&img) > 200, "silhouette has mass");
    }

    #[test]
    fn the_tint_replaces_rgb_and_alpha_carries_the_shape() {
        let img = image_for("ui/folder", 24, [137, 180, 250]);
        let bytes = img.to_rgba8().unwrap().as_bytes().to_vec();
        let (mut opaque, mut tinted, mut wrong) = (0, 0, 0);
        for px in bytes.chunks_exact(4) {
            if px[3] == 255 {
                opaque += 1;
                if px[0] == 137 && px[1] == 180 && px[2] == 250 {
                    tinted += 1;
                }
            } else if px[3] > 0 && px[0] != 137 {
                wrong += 1;
            }
        }
        assert!(opaque > 100, "silhouette should cover the canvas");
        assert_eq!(wrong, 0, "every pixel must carry the tint");
        assert!(tinted > 50, "most opaque pixels are fully tinted");
    }

    #[test]
    fn file_mark_cutouts_punch_transparent_holes() {
        // the doc mark's text lines are alpha-0 cuts, not painted strokes
        let img = image_for("file/doc", 48, [205, 214, 244]);
        let bytes = img.to_rgba8().unwrap().as_bytes().to_vec();
        let holes = bytes
            .chunks_exact(4)
            .filter(|px| px[3] == 0)
            .count();
        assert!(holes > 100, "cutout detail must stay transparent");
    }

    #[test]
    fn unknown_names_render_an_empty_image_without_panicking() {
        assert_eq!(image_for("no-such/icon", 16, [0, 0, 0]).size().width, 0);
        assert!(!exists("no-such/icon"));
        assert!(exists("ui/folder"));
    }

    #[test]
    fn repeated_lookups_hit_the_render_cache() {
        let a = image_for("tech/rust", 16, [222, 137, 106]);
        let b = image_for("tech/rust", 16, [222, 137, 106]);
        assert_eq!(a.size(), b.size());
        // different tint or size = a different cache entry, both render
        assert!(rendered_pixel_count(&image_for("tech/rust", 16, [0, 0, 0])) > 0);
        assert!(rendered_pixel_count(&image_for("tech/rust", 48, [222, 137, 106])) > 0);
    }

    #[test]
    fn brand_assets_keep_their_own_colors() {
        // simple-icons bake their official hex; python is #3776AB
        let img = image_brand("tech/python", 24);
        let bytes = img.to_rgba8().unwrap().as_bytes().to_vec();
        let (mut colored, mut other) = (0, 0);
        for px in bytes.chunks_exact(4) {
            if px[3] == 255 {
                if px[0] == 0x37 && px[1] == 0x76 && px[2] == 0xAB {
                    colored += 1;
                } else {
                    other += 1;
                }
            }
        }
        assert!(colored > 50, "brand RGB must survive rendering");
        assert!(other > 0, "anti-aliased edges blend, not replace");
    }

    #[test]
    fn every_asset_referenced_by_the_default_pack_exists() {
        // builtins/icons.janet is the pack source of truth; a name that
        // misses the registry renders as an empty image, so this catches
        // typos in either direction.
        let src = include_str!("../../../builtins/icons.janet");
        let mut count = 0;
        for prefix in ["ui/", "file/", "tech/", "providers/"] {
            let needle = &format!("\"{prefix}");
            let mut start = 0;
            while let Some(i) = src[start..].find(needle) {
                let name_start = start + i + 1;
                let name_end = src[name_start..]
                    .find('"')
                    .map(|j| name_start + j)
                    .expect("unterminated asset name in icons.janet");
                let name = &src[name_start..name_end];
                count += 1;
                assert!(
                    kernel::icons::assets::lookup(name).is_some(),
                    "default pack references missing asset {name:?}"
                );
                start = name_end;
            }
        }
        assert!(count > 100, "pack scan found too few references: {count}");
    }

    #[test]
    fn registry_groups_cover_all_families() {
        let groups = registry_groups();
        let names: Vec<&str> = groups.iter().map(|(g, _)| *g).collect();
        for family in ["ui", "file", "tech", "providers"] {
            assert!(names.contains(&family), "missing family {family}");
        }
        assert!(groups.iter().all(|(_, n)| !n.is_empty()));
    }
}
