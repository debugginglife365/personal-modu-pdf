//! 쪽 다루기: 용지 크기·배율 바꾸기, 한 쪽을 구역별로 나누기, 목차(북마크) 읽기, 포함된 이미지 꺼내기.
use crate::compose::{compose_pages, ComposeOpts};
use crate::error::{Error, Result};
use crate::render::{display_size, encode, Fmt};
use crate::session::Session;
use crate::split::{sanitize_name, unique_path};
use crate::types::*;
use pdfium_render::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::hash_map::DefaultHasher;
use std::collections::HashSet;
use std::hash::{Hash, Hasher};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResizeSpec {
    /// a3 a4 a5 b5 letter legal scale
    pub paper: String,
    /// paper == "scale"일 때 비율(%)
    #[serde(default = "hundred")]
    pub scale_pct: f32,
}
fn hundred() -> f32 {
    100.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Chapter {
    pub title: String,
    pub level: u32,
    /// 화면에 보이는 쪽 기준 시작 위치(1부터)
    pub start: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageScan {
    pub count: usize,
    pub unique: usize,
    pub pages_with_images: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImagesOut {
    pub files: Vec<String>,
    pub duplicates: usize,
    pub small: usize,
}

fn paper_pt(name: &str) -> Option<(f32, f32)> {
    Some(match name {
        "a3" => (841.89, 1190.55),
        "a4" => (595.28, 841.89),
        "a5" => (419.53, 595.28),
        "b5" => (498.90, 708.66),
        "letter" => (612.0, 792.0),
        "legal" => (612.0, 1008.0),
        _ => return None,
    })
}

fn hash_image(img: &image::DynamicImage) -> u64 {
    let mut h = DefaultHasher::new();
    img.width().hash(&mut h);
    img.height().hash(&mut h);
    img.to_rgba8().as_raw().hash(&mut h);
    h.finish()
}

impl Session {
    /// 쪽마다 용지(또는 배율)에 맞춰 크기를 바꾼 새 문서. 내용은 비율을 지켜 가운데에 맞춘다. 원본은 그대로 둔다.
    pub fn resize_document(&mut self, doc: u32, ids: Option<&[u64]>, spec: &ResizeSpec, name: &str) -> Result<DocState> {
        let scale = spec.paper == "scale";
        if scale && !(10.0..=400.0).contains(&spec.scale_pct) {
            return Err(Error::invalid("배율은 10~400% 사이여야 합니다"));
        }
        if !scale && paper_pt(&spec.paper).is_none() {
            return Err(Error::invalid("알 수 없는 용지 크기입니다"));
        }
        let pages = self.pages_for_save(doc, ids)?;
        let mut out = crate::rt::pdfium()?.create_new_pdf()?;
        for p in &pages {
            let (w, h) = display_size(p);
            let (mut pw, mut ph) = if scale { (w * spec.scale_pct / 100.0, h * spec.scale_pct / 100.0) } else { paper_pt(&spec.paper).unwrap() };
            if !scale && (w > h) != (pw > ph) {
                std::mem::swap(&mut pw, &mut ph); // 가로 쪽은 가로 용지로
            }
            let (composed, _warn) = compose_pages(self, &[p], &ComposeOpts::default())?;
            // PDFium의 1x1 모아찍기는 크기를 바꾸지 않고 복사만 하므로, 가로 2칸짜리 용지에 한 쪽만 얹고
            // 왼쪽 칸(원하는 용지 크기)만 남도록 쪽 영역을 줄인다. 두 번째 칸은 비어 있다.
            let paper = PdfPagePaperSize::Custom(PdfPoints::new(pw * 2.0), PdfPoints::new(ph));
            let tiled = composed.pages().tile_into_new_document(1, 2, paper)?;
            {
                let mut pg = tiled.pages().get(0)?;
                let r = PdfRect::new_from_values(0.0, 0.0, ph, pw);
                pg.boundaries_mut().set_media(r)?;
                pg.boundaries_mut().set_crop(r)?;
            }
            out.pages_mut().append(&tiled)?;
        }
        let bytes = out.save_to_bytes()?;
        self.open_bytes(name, bytes, None)
    }

    /// 선택한 쪽을 cols x rows 구역으로 나눠 구역마다 한 쪽씩 만든다(자르기 창만 달라지는 되돌릴 수 있는 편집).
    /// rtl이면 한 줄 안에서 오른쪽 칸부터 읽는 순서로 놓는다.
    pub fn pages_split_regions(&mut self, id: u32, ids: &[u64], cols: u8, rows: u8, rtl: bool) -> Result<(DocState, Vec<u64>)> {
        if cols == 0 || rows == 0 || cols > 4 || rows > 4 || cols * rows < 2 {
            return Err(Error::invalid("가로·세로 칸은 1~4이고 합쳐서 2칸 이상이어야 합니다"));
        }
        let mut counter = self.next_id;
        let mut new_ids = vec![];
        self.edit(id, |pages| {
            Self::check_ids(pages, ids)?;
            let mut out: Vec<Page> = Vec::with_capacity(pages.len() * 2);
            for p in pages.drain(..) {
                if p.deleted || !ids.contains(&p.id) {
                    out.push(p);
                    continue;
                }
                let c = p.crop.unwrap_or(Margins { l: 0.0, t: 0.0, r: 0.0, b: 0.0 });
                let (w, h) = (1.0 - c.l - c.r, 1.0 - c.t - c.b);
                let (cw, ch) = (w / cols as f32, h / rows as f32);
                for ri in 0..rows {
                    for k in 0..cols {
                        let ci = if rtl { cols - 1 - k } else { k };
                        let mut q = p.clone();
                        q.id = counter;
                        counter += 1;
                        for o in q.overlays.iter_mut() {
                            o.set_id(counter);
                            counter += 1;
                        }
                        q.crop = Some(Margins {
                            l: c.l + ci as f32 * cw,
                            t: c.t + ri as f32 * ch,
                            r: c.r + (cols - 1 - ci) as f32 * cw,
                            b: c.b + (rows - 1 - ri) as f32 * ch,
                        });
                        new_ids.push(q.id);
                        out.push(q);
                    }
                }
            }
            *pages = out;
            Ok(())
        })?;
        self.next_id = counter;
        Ok((self.state(id)?, new_ids))
    }

    /// 첫 원본 파일의 북마크(목차)를 화면에 보이는 쪽 위치로 바꾼 목록. level 이하만 담는다(1=가장 바깥 단계).
    pub fn chapters(&self, doc: u32, level: u32) -> Result<Vec<Chapter>> {
        let d = self.doc(doc)?;
        let visible: Vec<&Page> = d.pages.iter().filter(|p| !p.deleted).collect();
        let first_src = visible.iter().find_map(|p| if let PageSrc::Source { source, .. } = p.src { Some(source) } else { None });
        let Some(src_id) = first_src else { return Ok(vec![]) };
        let src = self.sources.get(&src_id).ok_or_else(|| Error::internal("원본 파일이 닫혔습니다"))?;
        let mut out: Vec<Chapter> = vec![];
        for b in src.doc.bookmarks().iter() {
            let mut lv = 1u32;
            let mut cur = b.parent();
            while let Some(p) = cur {
                lv += 1;
                cur = p.parent();
                if lv > 20 {
                    break;
                }
            }
            if lv > level {
                continue;
            }
            let Some(title) = b.title().map(|t| t.trim().to_string()).filter(|t| !t.is_empty()) else { continue };
            let Some(pi) = b.destination().and_then(|d| d.page_index().ok()) else { continue };
            let Some(pos) = visible.iter().position(|p| matches!(p.src, PageSrc::Source { source, page } if source == src_id && page as usize == pi as usize)) else { continue };
            out.push(Chapter { title, level: lv, start: pos + 1 });
        }
        out.sort_by_key(|c| c.start);
        out.dedup_by_key(|c| c.start); // 같은 쪽에서 시작하는 항목은 첫 항목만
        Ok(out)
    }

    fn visit_images(&self, doc: u32, ids: Option<&[u64]>, min_side: u32, mut f: impl FnMut(usize, image::DynamicImage, bool)) -> Result<()> {
        let pages = self.pages_for_save(doc, ids)?;
        for (i, p) in pages.iter().enumerate() {
            let PageSrc::Source { source, page } = p.src else { continue };
            let src = self.sources.get(&source).ok_or_else(|| Error::internal("원본 파일이 닫혔습니다"))?;
            let pg = src.doc.pages().get(page as i32)?;
            for o in pg.objects().iter() {
                let Some(im) = o.as_image_object() else { continue };
                let Ok(img) = im.get_processed_image(&src.doc) else { continue };
                let small = img.width().min(img.height()) < min_side;
                f(i + 1, img, small);
            }
        }
        Ok(())
    }

    /// 꺼낼 수 있는 이미지 수(중복·너무 작은 것 제외 전·후)
    pub fn image_scan(&self, doc: u32, ids: Option<&[u64]>, min_side: u32) -> Result<ImageScan> {
        let mut seen = HashSet::new();
        let mut pages = HashSet::new();
        let mut r = ImageScan::default();
        self.visit_images(doc, ids, min_side, |pos, img, small| {
            if small {
                return;
            }
            r.count += 1;
            pages.insert(pos);
            if seen.insert(hash_image(&img)) {
                r.unique += 1;
            }
        })?;
        r.pages_with_images = pages.len();
        Ok(r)
    }

    /// 포함된 이미지를 폴더에 PNG(또는 JPG)로 꺼낸다. 같은 그림이 여러 쪽에 있으면 한 번만, 너무 작은 것은 건너뛴다.
    pub fn extract_images(&self, doc: u32, ids: Option<&[u64]>, dir: &Path, min_side: u32, fmt: Fmt) -> Result<ImagesOut> {
        let base = sanitize_name(Path::new(&self.doc(doc)?.name).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default().as_str());
        let ext = if fmt == Fmt::Png { "png" } else { "jpg" };
        let mut seen = HashSet::new();
        let mut per_page: std::collections::HashMap<usize, usize> = Default::default();
        let mut out = ImagesOut::default();
        let mut err: Option<Error> = None;
        self.visit_images(doc, ids, min_side, |pos, img, small| {
            if err.is_some() {
                return;
            }
            if small {
                out.small += 1;
                return;
            }
            if !seen.insert(hash_image(&img)) {
                out.duplicates += 1;
                return;
            }
            let n = per_page.entry(pos).or_insert(0);
            *n += 1;
            let r = (|| -> Result<String> {
                let bytes = encode(&img, fmt, 92)?;
                let path = unique_path(dir, &format!("{base}_{pos:03}_{:02}.{ext}", *n));
                std::fs::write(&path, bytes)?;
                Ok(path.display().to_string())
            })();
            match r {
                Ok(p) => out.files.push(p),
                Err(e) => err = Some(e),
            }
        })?;
        match err {
            Some(e) => Err(e),
            None => Ok(out),
        }
    }
}
