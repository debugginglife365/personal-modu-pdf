//! 쪽 렌더링(PNG/JPEG), 썸네일 캐시, 스캔본 보정 필터.
use crate::compose::{compose_pages, ComposeOpts};
use crate::error::{Error, Result};
use crate::session::Session;
use crate::types::*;
use image::{DynamicImage, RgbaImage};
use pdfium_render::prelude::*;
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

pub const MAX_SIDE: u32 = 8192;
pub const MAX_AREA: u64 = 40_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fmt {
    Png,
    Jpg,
}

#[derive(Clone, Debug)]
pub struct RenderOpts {
    pub width_px: Option<u32>,
    pub scale: Option<f32>,
    pub fmt: Fmt,
    pub quality: u8,
    pub overlays: bool,
}

impl Default for RenderOpts {
    fn default() -> Self {
        RenderOpts { width_px: None, scale: Some(1.5), fmt: Fmt::Jpg, quality: 85, overlays: false }
    }
}

pub struct ThumbCache {
    map: HashMap<(u32, u64, u32), Arc<Vec<u8>>>,
    order: VecDeque<(u32, u64, u32)>,
    bytes: usize,
    cap: usize,
}

impl ThumbCache {
    pub fn new(cap: usize) -> Self {
        ThumbCache { map: HashMap::new(), order: VecDeque::new(), bytes: 0, cap }
    }
    pub fn get(&self, k: &(u32, u64, u32)) -> Option<Arc<Vec<u8>>> {
        self.map.get(k).cloned()
    }
    pub fn put(&mut self, k: (u32, u64, u32), v: Vec<u8>) -> Arc<Vec<u8>> {
        let a = Arc::new(v);
        self.bytes += a.len();
        if let Some(old) = self.map.insert(k, a.clone()) {
            self.bytes -= old.len();
        } else {
            self.order.push_back(k);
        }
        while self.bytes > self.cap {
            if let Some(o) = self.order.pop_front() {
                if let Some(v) = self.map.remove(&o) {
                    self.bytes -= v.len();
                }
            } else {
                break;
            }
        }
        a
    }
    pub fn drop_doc(&mut self, doc: u32) {
        self.map.retain(|k, _| k.0 != doc);
        self.order.retain(|k| k.0 != doc);
        self.bytes = self.map.values().map(|v| v.len()).sum();
    }
    pub fn len(&self) -> usize {
        self.map.len()
    }
    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }
}

/// 자르기·회전이 반영된 표시 크기(pt)
pub fn display_size(p: &Page) -> (f32, f32) {
    let (mut w, mut h) = (p.w_pt, p.h_pt);
    if let Some(c) = &p.crop {
        w *= 1.0 - c.l - c.r;
        h *= 1.0 - c.t - c.b;
    }
    if p.rot % 180 == 90 {
        (h, w)
    } else {
        (w, h)
    }
}

fn rect_from_corners(a: (f32, f32), b: (f32, f32)) -> Rect {
    Rect { x: a.0.min(b.0), y: a.1.min(b.1), w: (a.0 - b.0).abs(), h: (a.1 - b.1).abs() }
}

/// 화면(회전·자르기가 적용된 0~1) 사각형 -> 쪽 좌표(회전·자르기 전 0~1)
pub fn display_to_page(p: &Page, r: &Rect) -> Rect {
    let pt = |u: f32, v: f32| -> (f32, f32) {
        let (cx, cy) = match p.rot % 360 {
            90 => (v, 1.0 - u),
            180 => (1.0 - u, 1.0 - v),
            270 => (1.0 - v, u),
            _ => (u, v),
        };
        match &p.crop {
            Some(c) => (c.l + cx * (1.0 - c.l - c.r), c.t + cy * (1.0 - c.t - c.b)),
            None => (cx, cy),
        }
    };
    rect_from_corners(pt(r.x, r.y), pt(r.right(), r.bottom()))
}

/// 쪽 좌표(회전·자르기 전) 사각형 -> 화면(회전·자르기 적용) 좌표. display_to_page의 반대
pub fn page_to_display(p: &Page, r: &Rect) -> Rect {
    let pt = |x: f32, y: f32| -> (f32, f32) {
        let (cx, cy) = match &p.crop {
            Some(c) => ((x - c.l) / (1.0 - c.l - c.r).max(1e-6), (y - c.t) / (1.0 - c.t - c.b).max(1e-6)),
            None => (x, y),
        };
        match p.rot % 360 {
            90 => (1.0 - cy, cx),
            180 => (1.0 - cx, 1.0 - cy),
            270 => (cy, 1.0 - cx),
            _ => (cx, cy),
        }
    };
    rect_from_corners(pt(r.x, r.y), pt(r.right(), r.bottom()))
}

pub fn apply_adjust(img: &mut RgbaImage, a: &Adjust) {
    let b = a.brightness.clamp(-1.0, 1.0) * 255.0;
    let c255 = a.contrast.clamp(-1.0, 1.0) * 255.0;
    let f = (259.0 * (c255 + 255.0)) / (255.0 * (259.0 - c255));
    for px in img.pixels_mut() {
        let mut ch = [px[0] as f32, px[1] as f32, px[2] as f32];
        if a.grayscale || a.threshold {
            let l = ch[0] * 0.299 + ch[1] * 0.587 + ch[2] * 0.114;
            ch = [l, l, l];
        }
        for v in ch.iter_mut() {
            *v = (f * (*v + b - 128.0) + 128.0).clamp(0.0, 255.0);
        }
        if a.threshold {
            let t = if ch[0] > 128.0 { 255.0 } else { 0.0 };
            ch = [t, t, t];
        }
        px[0] = ch[0] as u8;
        px[1] = ch[1] as u8;
        px[2] = ch[2] as u8;
    }
}

pub fn rotate_image(img: DynamicImage, rot: u16) -> DynamicImage {
    match rot % 360 {
        90 => img.rotate90(),
        180 => img.rotate180(),
        270 => img.rotate270(),
        _ => img,
    }
}

pub fn encode(img: &DynamicImage, fmt: Fmt, quality: u8) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    match fmt {
        Fmt::Png => img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)?,
        Fmt::Jpg => {
            let rgb = DynamicImage::ImageRgb8(img.to_rgb8());
            let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality.clamp(1, 100));
            rgb.write_with_encoder(enc)?;
        }
    }
    Ok(out)
}

fn check_size(w: u32, h: u32) -> Result<()> {
    if w == 0 || h == 0 || w > MAX_SIDE || h > MAX_SIDE || (w as u64 * h as u64) > MAX_AREA {
        return Err(Error::new("TOO_LARGE", "이 배율로는 쪽을 그릴 수 없습니다. 배율을 낮추세요."));
    }
    Ok(())
}

fn render_to_image(pg: &PdfPage, w: u32, h: u32) -> Result<DynamicImage> {
    let cfg = PdfRenderConfig::new().set_target_size(w as i32, h as i32).set_clear_color(PdfColor::WHITE).render_form_data(true);
    let bmp = pg.render_with_config(&cfg)?;
    Ok(bmp.as_image()?)
}

impl Session {
    pub fn find_page(&self, doc: u32, page: u64) -> Result<&Page> {
        self.doc(doc)?.pages.iter().find(|p| p.id == page).ok_or_else(|| Error::no_page(page))
    }

    /// 사용자 회전·자르기·보정이 반영된 쪽 이미지. `dpi_scale`은 1.0=72dpi.
    pub fn render_image(&self, doc: u32, page_id: u64, o: &RenderOpts) -> Result<DynamicImage> {
        let page = self.find_page(doc, page_id)?.clone();
        self.render_entry(&page, o)
    }

    pub fn render_entry(&self, page: &Page, o: &RenderOpts) -> Result<DynamicImage> {
        let (dw, dh) = display_size(page);
        let scale = match (o.width_px, o.scale) {
            (Some(w), _) => w as f32 / dw,
            (None, Some(s)) => s,
            _ => 1.5,
        };
        let (wpx, hpx) = ((dw * scale).round().max(1.0) as u32, (dh * scale).round().max(1.0) as u32);
        check_size(wpx, hpx)?;
        let mut img: DynamicImage;
        if o.overlays {
            let mut p2 = page.clone();
            p2.adjust = None;
            let (doc, _w) = compose_pages(self, &[&p2], &ComposeOpts::default())?;
            let pg = doc.pages().get(0)?;
            img = render_to_image(&pg, wpx, hpx)?;
        } else {
            match page.src {
                PageSrc::Blank { .. } => {
                    img = DynamicImage::ImageRgba8(RgbaImage::from_pixel(wpx, hpx, image::Rgba([255, 255, 255, 255])));
                }
                PageSrc::Source { source, page: pi } => {
                    let src = self.sources.get(&source).ok_or_else(|| Error::internal("원본 파일이 닫혔습니다"))?;
                    let pg = src.doc.pages().get(pi as i32)?;
                    // 기본 쪽을 그린 뒤 자르고 돌린다
                    let (bw, bh) = (page.w_pt * scale, page.h_pt * scale);
                    let (bwp, bhp) = (bw.round().max(1.0) as u32, bh.round().max(1.0) as u32);
                    check_size(bwp, bhp)?;
                    let full = render_to_image(&pg, bwp, bhp)?;
                    let cropped = match &page.crop {
                        Some(c) => {
                            let x = (c.l * bwp as f32).round() as u32;
                            let y = (c.t * bhp as f32).round() as u32;
                            let w = ((1.0 - c.l - c.r) * bwp as f32).round().max(1.0) as u32;
                            let h = ((1.0 - c.t - c.b) * bhp as f32).round().max(1.0) as u32;
                            full.crop_imm(x, y, w.min(bwp - x.min(bwp - 1)), h.min(bhp - y.min(bhp - 1)))
                        }
                        None => full,
                    };
                    img = rotate_image(cropped, page.rot);
                }
            }
        }
        if let Some(a) = &page.adjust {
            let mut rgba = img.to_rgba8();
            apply_adjust(&mut rgba, a);
            img = DynamicImage::ImageRgba8(rgba);
        }
        Ok(img)
    }

    pub fn render_page(&self, doc: u32, page: u64, o: &RenderOpts) -> Result<Vec<u8>> {
        let img = self.render_image(doc, page, o)?;
        encode(&img, o.fmt, o.quality)
    }

    pub fn render_thumb(&mut self, doc: u32, page: u64, width: u32) -> Result<Arc<Vec<u8>>> {
        let key = (doc, page, width);
        if let Some(v) = self.thumbs.get(&key) {
            return Ok(v);
        }
        let o = RenderOpts { width_px: Some(width.clamp(16, 2048)), scale: None, fmt: Fmt::Jpg, quality: 75, overlays: true };
        let bytes = self.render_page(doc, page, &o)?;
        Ok(self.thumbs.put(key, bytes))
    }
}
