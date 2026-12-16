use image::{imageops::FilterType, RgbaImage};
use std::sync::OnceLock;

const LOGO_PNG: &[u8] = include_bytes!("../assets/logo.png");

fn logo() -> Option<&'static RgbaImage> {
    static L: OnceLock<Option<RgbaImage>> = OnceLock::new();
    L.get_or_init(|| image::load_from_memory_with_format(LOGO_PNG, image::ImageFormat::Png).ok().map(|i| i.to_rgba8()))
        .as_ref()
}

pub fn logo_rgba(size: u32) -> Option<(Vec<u8>, u32, u32)> {
    let img = logo()?;
    let r = image::imageops::resize(img, size, size, FilterType::Lanczos3);
    Some((r.into_raw(), size, size))
}
