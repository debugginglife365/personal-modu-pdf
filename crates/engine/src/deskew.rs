//! 기울어진 스캔 바로잡기. 기울기를 재서 돌린 그림으로 그 쪽을 바꾼다(화면·가림·OCR 좌표가 그대로 맞도록).
use crate::error::{Error, Result};
use crate::imagepdf::{write_image_pdf, ImgPage};
use crate::render::{display_size, encode, Fmt, RenderOpts};
use crate::session::Session;
use crate::types::*;
use image::{DynamicImage, Rgb, RgbImage};
use serde::Serialize;

pub const MAX_DEG: f32 = 10.0;
const MIN_DEG: f32 = 0.15;

/// 오른쪽으로 갈수록 내려가면 +(도). 글자 줄이 가장 또렷하게 모이는 각도를 찾는다.
pub fn detect(img: &DynamicImage) -> f32 {
    let g = img.thumbnail(1000, 1400).to_luma8();
    let (w, h) = g.dimensions();
    let mean = g.pixels().map(|p| p[0] as u64).sum::<u64>() / (w as u64 * h as u64).max(1);
    let cut = (mean as f32 * 0.75) as u8;
    // 가장자리의 스캔 그림자는 뺀다
    let (mx, my) = (w / 25, h / 25);
    let pts: Vec<(f32, f32)> = g.enumerate_pixels().filter(|(x, y, p)| p[0] < cut && *x >= mx && *x < w - mx && *y >= my && *y < h - my).map(|(x, y, _)| (x as f32, y as f32)).collect();
    if pts.len() < 200 {
        return 0.0;
    }
    let score = |deg: f32| {
        let (s, c) = deg.to_radians().sin_cos();
        let mut bins = vec![0u32; (h + w) as usize * 2];
        for (x, y) in &pts {
            let i = (y * c - x * s + w as f32).max(0.0) as usize;
            if let Some(b) = bins.get_mut(i) {
                *b += 1;
            }
        }
        bins.iter().map(|b| (*b as f64).powi(2)).sum::<f64>()
    };
    let best = |from: f32, to: f32, step: f32| {
        let n = ((to - from) / step).round() as i32;
        (0..=n).map(|i| from + i as f32 * step).map(|a| (a, score(a))).max_by(|a, b| a.1.total_cmp(&b.1)).map_or(0.0, |x| x.0)
    };
    let a = best(-MAX_DEG, MAX_DEG, 0.25);
    best(a - 0.25, a + 0.25, 0.05)
}

/// `deg`만큼 기운 그림을 바로 세운다(크기 유지, 빈 곳은 흰색).
pub fn straighten(img: &RgbImage, deg: f32) -> RgbImage {
    let (w, h) = img.dimensions();
    let (s, c) = deg.to_radians().sin_cos();
    let (cx, cy) = ((w as f32 - 1.0) / 2.0, (h as f32 - 1.0) / 2.0);
    let at = |x: i64, y: i64| if x < 0 || y < 0 || x >= w as i64 || y >= h as i64 { [255u8; 3] } else { img.get_pixel(x as u32, y as u32).0 };
    RgbImage::from_fn(w, h, |x, y| {
        let (dx, dy) = (x as f32 - cx, y as f32 - cy);
        let (sx, sy) = (c * dx - s * dy + cx, s * dx + c * dy + cy);
        let (x0, y0) = (sx.floor() as i64, sy.floor() as i64);
        let (fx, fy) = (sx - x0 as f32, sy - y0 as f32);
        let (a, b, d, e) = (at(x0, y0), at(x0 + 1, y0), at(x0, y0 + 1), at(x0 + 1, y0 + 1));
        Rgb(std::array::from_fn(|i| {
            let top = a[i] as f32 * (1.0 - fx) + b[i] as f32 * fx;
            let bot = d[i] as f32 * (1.0 - fx) + e[i] as f32 * fx;
            (top * (1.0 - fy) + bot * fy).round() as u8
        }))
    })
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeskewResult {
    pub doc: DocState,
    pub fixed: usize,
    /// 이미 바른 쪽
    pub straight: usize,
    /// 가림상자·서명 등이 있어 건너뛴 쪽(위치가 어긋날 수 있다)
    pub skipped: usize,
}

impl Session {
    /// `angle`이 없으면 쪽마다 자동으로 잰다. 있으면 그 각도(기운 정도, 도)만큼 바로 세운다.
    pub fn pages_deskew(&mut self, id: u32, ids: &[u64], angle: Option<f32>) -> Result<DeskewResult> {
        if angle.is_some_and(|a| !a.is_finite() || a.abs() > MAX_DEG) {
            return Err(Error::invalid("각도는 -10°에서 10° 사이로 정해 주세요"));
        }
        let (mut straight, mut skipped) = (0, 0);
        let mut made: Vec<(u64, Page)> = vec![];
        for pid in ids {
            let page = self.find_page(id, *pid)?.clone();
            if !page.overlays.is_empty() {
                skipped += 1;
                continue;
            }
            let mut base = page.clone();
            base.adjust = None;
            let img = self.render_entry(&base, &RenderOpts { width_px: None, scale: Some(200.0 / 72.0), fmt: Fmt::Jpg, quality: 92, overlays: false })?;
            let deg = angle.unwrap_or_else(|| detect(&img));
            if deg.abs() < MIN_DEG {
                straight += 1;
                continue;
            }
            let out = DynamicImage::ImageRgb8(straighten(&img.to_rgb8(), deg));
            let (w_pt, h_pt) = display_size(&base);
            let pdf = write_image_pdf(&[ImgPage { jpeg: encode(&out, Fmt::Jpg, 90)?, w_px: out.width(), h_px: out.height(), gray: false, w_pt, h_pt, words: vec![], place: None }]);
            let sid = self.add_source("바로잡은 쪽", None, pdf, None)?;
            let mut new = self.make_pages(sid).remove(0);
            new.id = page.id;
            new.adjust = page.adjust;
            made.push((page.id, new));
        }
        let fixed = made.len();
        if fixed > 0 {
            self.edit(id, |pages| {
                for p in pages.iter_mut() {
                    if let Some((_, n)) = made.iter().find(|(i, _)| *i == p.id) {
                        *p = n.clone();
                    }
                }
                Ok(())
            })?;
        }
        Ok(DeskewResult { doc: self.state(id)?, fixed, straight, skipped })
    }
}
