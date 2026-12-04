//! Writes the app icon used by the packaging scripts:
//! `cargo run -p gibberishfix --example gen_icon -- out.png` (1024×1024 PNG) or
//! `cargo run -p gibberishfix --example gen_icon -- out.ico` (Windows icon with
//! PNG-compressed 16–256 px images).
#[allow(dead_code)]
#[path = "../src/icon.rs"]
mod icon;

const TOP: [u8; 3] = [76, 141, 255];
const BOTTOM: [u8; 3] = [37, 71, 214];

fn png(size: u32) -> Vec<u8> {
    let rgba = icon::render(size, [255, 255, 255], Some((TOP, BOTTOM)));
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, size, size);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().and_then(|mut w| w.write_image_data(&rgba)).expect("encode png");
    out
}

fn ico(sizes: &[u32]) -> Vec<u8> {
    let images: Vec<Vec<u8>> = sizes.iter().map(|&s| png(s)).collect();
    let mut out = Vec::new();
    out.extend_from_slice(&[0, 0, 1, 0]);
    out.extend_from_slice(&(sizes.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * sizes.len() as u32;
    for (&s, img) in sizes.iter().zip(&images) {
        let dim = if s >= 256 { 0 } else { s as u8 }; // 0 means 256
        out.extend_from_slice(&[dim, dim, 0, 0]);
        out.extend_from_slice(&1u16.to_le_bytes()); // planes
        out.extend_from_slice(&32u16.to_le_bytes()); // bpp
        out.extend_from_slice(&(img.len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += img.len() as u32;
    }
    for img in images {
        out.extend_from_slice(&img);
    }
    out
}

fn main() {
    let out = std::env::args().nth(1).expect("usage: gen_icon <out.png|out.ico>");
    let bytes = if out.ends_with(".ico") { ico(&[16, 24, 32, 48, 64, 256]) } else { png(1024) };
    std::fs::write(&out, bytes).expect("write icon");
}
