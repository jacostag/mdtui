use super::*;

impl App {
    pub fn ensure_gif_animation(&mut self, path: &Path) -> Option<&GifAnimation> {
        if !self.kitty.animation
            || !path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("gif"))
        {
            return None;
        }
        if !self.gif_cache.contains_key(path) {
            let id = self.next_gif_id;
            self.next_gif_id = self.next_gif_id.wrapping_add(1).max(1);
            let anim = kitty::load_gif_animation(path, id);
            self.gif_cache.insert(path.to_path_buf(), anim);
        }
        self.gif_cache.get(path).and_then(Option::as_ref)
    }

    pub fn ensure_image_protocol(&mut self, path: &Path) -> Option<&mut StatefulProtocol> {
        let picker = self.image_picker.as_mut()?;
        if !self.image_cache.contains_key(path) {
            let dyn_img = if path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("svg") || e.eq_ignore_ascii_case("svgz"))
            {
                load_svg_image(path)?
            } else {
                image::ImageReader::open(path).ok()?.decode().ok()?
            };
            let protocol = picker.new_resize_protocol(dyn_img);
            self.image_cache.insert(path.to_path_buf(), protocol);
        }
        self.image_cache.get_mut(path)
    }
}

/// Rasterize an SVG/SVGZ file via `resvg` (transparent background, system fonts, max 1024px wide).
pub(super) fn load_svg_image(path: &Path) -> Option<image::DynamicImage> {
    let data = fs::read(path).ok()?;
    let mut opt = resvg::usvg::Options::default();
    opt.fontdb_mut().load_system_fonts();
    let tree = resvg::usvg::Tree::from_data(&data, &opt).ok()?;
    let size = tree.size();
    let max_w = 1024.0f32;
    let scale = if size.width() > max_w {
        max_w / size.width()
    } else {
        1.0
    };
    let w = (size.width() * scale).ceil().max(1.0) as u32;
    let h = (size.height() * scale).ceil().max(1.0) as u32;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(w, h)?;
    let transform = resvg::tiny_skia::Transform::from_scale(scale, scale);
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    // Un-premultiply RGBA pixels for `image::RgbaImage`.
    let mut rgba = pixmap.take();
    for px in rgba.as_chunks_mut::<4>().0 {
        let a = px[3] as u32;
        if a > 0 && a < 255 {
            px[0] = ((px[0] as u32 * 255 + a / 2) / a).min(255) as u8;
            px[1] = ((px[1] as u32 * 255 + a / 2) / a).min(255) as u8;
            px[2] = ((px[2] as u32 * 255 + a / 2) / a).min(255) as u8;
        }
    }
    let img = image::RgbaImage::from_raw(w, h, rgba)?;
    Some(image::DynamicImage::ImageRgba8(img))
}
