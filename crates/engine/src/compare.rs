//! 두 문서 비교: 쪽을 맞춰 보고(글자가 같은 쪽을 기준으로 끼어든·빠진 쪽을 찾음) 글자 차이와 그림 차이를 보여 준다.
use crate::error::Result;
use crate::render::{display_size, encode, Fmt, RenderOpts};
use crate::session::Session;
use crate::types::*;
use base64::Engine as _;
use image::{DynamicImage, GrayImage, Rgba, RgbaImage};
use serde::{Deserialize, Serialize};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

const PIXEL_CHANGED: f32 = 0.0015;
const VISUAL_ALL_LIMIT: usize = 80;
const WORD_DIFF_CAP: usize = 2500;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompareRow {
    /// 문서 A의 쪽 번호(1부터). 없으면 B에만 있는 쪽
    pub a: Option<usize>,
    pub b: Option<usize>,
    /// same changed added removed
    pub status: String,
    pub added: usize,
    pub removed: usize,
    /// 그림 차이 비율(0~1). 계산하지 않았으면 None
    pub pixel: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompareReport {
    pub pages_a: usize,
    pub pages_b: usize,
    pub rows: Vec<CompareRow>,
    pub changed: usize,
    pub same: usize,
    pub added_pages: usize,
    pub removed_pages: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiffTok {
    pub t: String,
    /// eq del ins
    pub op: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompareDetail {
    pub text_a: Vec<DiffTok>,
    pub text_b: Vec<DiffTok>,
    pub has_text_a: bool,
    pub has_text_b: bool,
    /// 그림 차이를 칠한 PNG(data URL). 없으면 None
    pub image: Option<String>,
    pub pixel: f32,
}

struct PageInfo {
    words: Vec<String>,
    has_text: bool,
    sig: Option<u64>,
    /// 단어 해시를 정렬한 것(비슷한 쪽 찾기용)
    hashes: Vec<u64>,
}

fn word_hash(w: &str) -> u64 {
    let mut h = DefaultHasher::new();
    w.hash(&mut h);
    h.finish()
}

/// 단어 묶음이 얼마나 겹치는지(0~1)
fn similarity(a: &[u64], b: &[u64]) -> f32 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let (mut i, mut j, mut inter) = (0, 0, 0usize);
    while i < a.len() && j < b.len() {
        match a[i].cmp(&b[j]) {
            std::cmp::Ordering::Equal => {
                inter += 1;
                i += 1;
                j += 1;
            }
            std::cmp::Ordering::Less => i += 1,
            std::cmp::Ordering::Greater => j += 1,
        }
    }
    inter as f32 / (a.len() + b.len() - inter) as f32
}

/// 두 문서의 쪽을 맞춘다. 글자가 같은 쪽이 가장 강한 기준이고, 비슷한 쪽, 둘 다 글자가 없는 쪽(스캔) 순으로 짝을 짓는다.
/// 짝이 없는 쪽은 끼어든(added)·빠진(removed) 쪽이다. 반환: (A쪽, B쪽, 글자가 같아 맞춘 짝인지)
fn align(ia: &[PageInfo], ib: &[PageInfo]) -> Vec<(Option<usize>, Option<usize>, bool)> {
    let (n, m) = (ia.len(), ib.len());
    let weight = |i: usize, j: usize| -> u32 {
        let (x, y) = (&ia[i], &ib[j]);
        match (x.has_text, y.has_text) {
            (true, true) => {
                if x.sig == y.sig {
                    4
                } else if similarity(&x.hashes, &y.hashes) >= 0.4 {
                    2
                } else {
                    0
                }
            }
            (false, false) => 1,
            _ => 0,
        }
    };
    let mut pairs = vec![];
    if n * m > 4_000_000 {
        // 너무 커서 정밀하게 맞추지 않고 같은 번호끼리 짝짓는다
        for k in 0..n.max(m) {
            pairs.push((if k < n { Some(k) } else { None }, if k < m { Some(k) } else { None }, k < n && k < m && ia[k].sig.is_some() && ia[k].sig == ib[k].sig));
        }
        return pairs;
    }
    let w = m + 1;
    let mut dp = vec![0u32; (n + 1) * w];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            let wt = weight(i, j);
            let mut best = dp[(i + 1) * w + j].max(dp[i * w + j + 1]);
            if wt > 0 {
                best = best.max(dp[(i + 1) * w + j + 1] + wt);
            }
            dp[i * w + j] = best;
        }
    }
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        let wt = weight(i, j);
        if wt > 0 && dp[i * w + j] == dp[(i + 1) * w + j + 1] + wt {
            pairs.push((Some(i), Some(j), ia[i].sig.is_some() && ia[i].sig == ib[j].sig));
            i += 1;
            j += 1;
        } else if dp[(i + 1) * w + j] >= dp[i * w + j + 1] {
            pairs.push((Some(i), None, false));
            i += 1;
        } else {
            pairs.push((None, Some(j), false));
            j += 1;
        }
    }
    while i < n {
        pairs.push((Some(i), None, false));
        i += 1;
    }
    while j < m {
        pairs.push((None, Some(j), false));
        j += 1;
    }
    pairs
}

/// 최장 공통 부분열의 (i, j) 짝. 너무 크면 앞에서부터 같은 것만 맞춘다.
fn lcs_pairs<T: Eq>(a: &[T], b: &[T], cap: usize) -> Vec<(usize, usize)> {
    let (n, m) = (a.len(), b.len());
    if n == 0 || m == 0 {
        return vec![];
    }
    if n > cap || m > cap {
        // 앞·뒤에서 같은 것을 먼저 맞추고 가운데는 건너뛴다
        let mut out = vec![];
        let mut i = 0;
        while i < n.min(m) && a[i] == b[i] {
            out.push((i, i));
            i += 1;
        }
        let mut k = 0;
        let mut tail = vec![];
        while k < n.min(m) - i && a[n - 1 - k] == b[m - 1 - k] {
            tail.push((n - 1 - k, m - 1 - k));
            k += 1;
        }
        tail.reverse();
        out.extend(tail);
        return out;
    }
    let w = m + 1;
    let mut dp = vec![0u16; (n + 1) * w];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i * w + j] = if a[i] == b[j] { dp[(i + 1) * w + j + 1] + 1 } else { dp[(i + 1) * w + j].max(dp[i * w + j + 1]) };
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut out = vec![];
    while i < n && j < m {
        if a[i] == b[j] {
            out.push((i, j));
            i += 1;
            j += 1;
        } else if dp[(i + 1) * w + j] >= dp[i * w + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}

fn word_diff(a: &[String], b: &[String]) -> (Vec<DiffTok>, Vec<DiffTok>, usize, usize) {
    let pairs = lcs_pairs(a, b, WORD_DIFF_CAP);
    let (mut ta, mut tb) = (vec![], vec![]);
    let (mut i, mut j) = (0, 0);
    let (mut del, mut ins) = (0, 0);
    let mut push = |ta: &mut Vec<DiffTok>, tb: &mut Vec<DiffTok>, ei: usize, ej: usize, i: &mut usize, j: &mut usize| {
        while *i < ei {
            ta.push(DiffTok { t: a[*i].clone(), op: "del".into() });
            del += 1;
            *i += 1;
        }
        while *j < ej {
            tb.push(DiffTok { t: b[*j].clone(), op: "ins".into() });
            ins += 1;
            *j += 1;
        }
    };
    for (pi, pj) in pairs {
        push(&mut ta, &mut tb, pi, pj, &mut i, &mut j);
        ta.push(DiffTok { t: a[pi].clone(), op: "eq".into() });
        tb.push(DiffTok { t: b[pj].clone(), op: "eq".into() });
        i = pi + 1;
        j = pj + 1;
    }
    push(&mut ta, &mut tb, a.len(), b.len(), &mut i, &mut j);
    (ta, tb, del, ins)
}

impl Session {
    fn page_info(&self, p: &Page) -> Result<PageInfo> {
        match self.page_chars(p)? {
            Some(pc) if pc.has_text() => {
                let words: Vec<String> = pc.string().split_whitespace().map(|w| w.replace('\u{a0}', "")).filter(|w| !w.is_empty()).collect();
                let mut h = DefaultHasher::new();
                words.hash(&mut h);
                let mut hashes: Vec<u64> = words.iter().map(|w| word_hash(w)).collect();
                hashes.sort_unstable();
                Ok(PageInfo { has_text: true, sig: Some(h.finish()), words, hashes })
            }
            _ => Ok(PageInfo { words: vec![], has_text: false, sig: None, hashes: vec![] }),
        }
    }

    fn gray_thumb(&self, p: &Page, w: u32) -> Result<DynamicImage> {
        let mut p2 = p.clone();
        p2.adjust = None;
        self.render_entry(&p2, &RenderOpts { width_px: Some(w), scale: None, fmt: Fmt::Png, quality: 70, overlays: false })
    }

    /// 두 쪽을 같은 크기로 그려 다른 픽셀의 비율과 그림(원하면)을 돌려준다
    fn pixel_diff(&self, pa: &Page, pb: &Page, w: u32, paint: bool) -> Result<(f32, Option<RgbaImage>)> {
        let ia = self.gray_thumb(pa, w)?.to_luma8();
        let ib_full = self.gray_thumb(pb, w)?;
        let (aw, ah) = ia.dimensions();
        let ib: GrayImage = image::imageops::resize(&ib_full.to_luma8(), aw, ah, image::imageops::FilterType::Triangle);
        let mut diff = 0u64;
        let mut out = if paint { Some(RgbaImage::new(aw, ah)) } else { None };
        for y in 0..ah {
            for x in 0..aw {
                let (a, b) = (ia.get_pixel(x, y)[0] as i32, ib.get_pixel(x, y)[0] as i32);
                let d = (a - b).abs() > 60;
                if d {
                    diff += 1;
                }
                if let Some(o) = out.as_mut() {
                    let light = (255.0 - (255 - a) as f32 * 0.4) as u8;
                    o.put_pixel(x, y, if d { if a < b { Rgba([220, 40, 40, 255]) } else { Rgba([20, 150, 70, 255]) } } else { Rgba([light, light, light, 255]) });
                }
            }
        }
        Ok((diff as f32 / (aw * ah).max(1) as f32, out))
    }

    pub fn compare_documents(&self, a: u32, b: u32) -> Result<CompareReport> {
        let va: Vec<Page> = self.doc(a)?.pages.iter().filter(|p| !p.deleted).cloned().collect();
        let vb: Vec<Page> = self.doc(b)?.pages.iter().filter(|p| !p.deleted).cloned().collect();
        let ia: Vec<PageInfo> = va.iter().map(|p| self.page_info(p)).collect::<Result<_>>()?;
        let ib: Vec<PageInfo> = vb.iter().map(|p| self.page_info(p)).collect::<Result<_>>()?;
        let pairs = align(&ia, &ib);
        let all_visual = va.len().max(vb.len()) <= VISUAL_ALL_LIMIT;
        let mut rows = vec![];
        for (i, j, same_text) in pairs {
            let row = match (i, j) {
                (Some(i), None) => CompareRow { a: Some(i + 1), b: None, status: "removed".into(), added: 0, removed: ia[i].words.len(), pixel: None },
                (None, Some(j)) => CompareRow { a: None, b: Some(j + 1), status: "added".into(), added: ib[j].words.len(), removed: 0, pixel: None },
                (Some(i), Some(j)) => {
                    let (removed, added) = if same_text {
                        (0, 0)
                    } else if ia[i].has_text && ib[j].has_text {
                        let (_, _, d, n) = word_diff(&ia[i].words, &ib[j].words);
                        (d, n)
                    } else {
                        (ia[i].words.len(), ib[j].words.len())
                    };
                    let need_pixel = !(ia[i].has_text && ib[j].has_text) || all_visual;
                    let pixel = if need_pixel { Some(self.pixel_diff(&va[i], &vb[j], 320, false)?.0) } else { None };
                    let changed = added + removed > 0 || pixel.map_or(false, |p| p > PIXEL_CHANGED);
                    CompareRow { a: Some(i + 1), b: Some(j + 1), status: if changed { "changed" } else { "same" }.into(), added, removed, pixel }
                }
                (None, None) => continue,
            };
            rows.push(row);
        }
        let count = |s: &str| rows.iter().filter(|r| r.status == s).count();
        Ok(CompareReport { pages_a: va.len(), pages_b: vb.len(), changed: count("changed"), same: count("same"), added_pages: count("added"), removed_pages: count("removed"), rows })
    }

    /// 한 쌍의 쪽(1부터, 없으면 None)의 글자 차이와 그림 차이
    pub fn compare_detail(&self, a: u32, b: u32, pa: Option<usize>, pb: Option<usize>) -> Result<CompareDetail> {
        let pick = |doc: u32, n: Option<usize>| -> Result<Option<Page>> {
            Ok(match n {
                Some(n) => self.doc(doc)?.pages.iter().filter(|p| !p.deleted).nth(n.saturating_sub(1)).cloned(),
                None => None,
            })
        };
        let (xa, xb) = (pick(a, pa)?, pick(b, pb)?);
        let ia = xa.as_ref().map(|p| self.page_info(p)).transpose()?;
        let ib = xb.as_ref().map(|p| self.page_info(p)).transpose()?;
        let (wa, wb) = (ia.as_ref().map(|i| i.words.clone()).unwrap_or_default(), ib.as_ref().map(|i| i.words.clone()).unwrap_or_default());
        let (ta, tb, _, _) = word_diff(&wa, &wb);
        let (mut image, mut pixel) = (None, 0.0);
        match (&xa, &xb) {
            (Some(x), Some(y)) => {
                let w = 700.min(display_size(x).0.max(300.0) as u32 * 2);
                let (ratio, img) = self.pixel_diff(x, y, w, true)?;
                pixel = ratio;
                if let Some(img) = img {
                    let png = encode(&DynamicImage::ImageRgba8(img), Fmt::Png, 90)?;
                    image = Some(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png)));
                }
            }
            _ => {}
        }
        Ok(CompareDetail { text_a: ta, text_b: tb, has_text_a: ia.as_ref().map_or(false, |i| i.has_text), has_text_b: ib.as_ref().map_or(false, |i| i.has_text), image, pixel })
    }
}
