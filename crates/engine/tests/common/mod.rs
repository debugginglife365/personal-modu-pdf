#![allow(dead_code)]
pub mod server;
use modupdf_engine::render::{Fmt, RenderOpts};
use modupdf_engine::types::*;
use modupdf_engine::*;

pub fn open(s: &mut Session, name: &str, bytes: Vec<u8>) -> DocState {
    s.open_bytes(name, bytes, None).expect("open")
}

pub fn render_gray(s: &Session, doc: u32, page: u64, scale: f32, ov: bool) -> image::GrayImage {
    let img = s.render_image(doc, page, &RenderOpts { width_px: None, scale: Some(scale), fmt: Fmt::Png, quality: 90, overlays: ov }).unwrap();
    img.to_luma8()
}

/// 표시 좌표(0~1, 회전 반영된 보이는 쪽 기준) 사각형 안의 검은 점 비율
pub fn ink(img: &image::GrayImage, r: &Rect) -> f32 {
    let (w, h) = img.dimensions();
    let (x0, y0) = ((r.x * w as f32) as u32, (r.y * h as f32) as u32);
    let (x1, y1) = (((r.right() * w as f32) as u32).min(w), ((r.bottom() * h as f32) as u32).min(h));
    let mut n = 0u32;
    let mut t = 0u32;
    for y in y0..y1 {
        for x in x0..x1 {
            t += 1;
            if img.get_pixel(x, y)[0] < 128 {
                n += 1;
            }
        }
    }
    if t == 0 {
        0.0
    } else {
        n as f32 / t as f32
    }
}

/// API.md의 "기본 → 화면" 변환
pub fn to_screen(r: &Rect, rot: u16) -> Rect {
    let p = |x: f32, y: f32| match rot % 360 {
        90 => (1.0 - y, x),
        180 => (1.0 - x, 1.0 - y),
        270 => (y, 1.0 - x),
        _ => (x, y),
    };
    let (a, b) = p(r.x, r.y);
    let (c, d) = p(r.right(), r.bottom());
    Rect { x: a.min(c), y: b.min(d), w: (a - c).abs(), h: (b - d).abs() }
}

pub fn tmpdir() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

pub fn extract_all(bytes: Vec<u8>) -> String {
    let doc = rt::pdfium().unwrap().load_pdf_from_byte_vec(bytes, None).unwrap();
    let mut s = String::new();
    for i in 0..doc.pages().len() {
        let t = doc.pages().get(i).unwrap().text().unwrap().all();
        s.push_str(&t.replace('\u{a0}', " "));
        s.push('\n');
    }
    s
}
