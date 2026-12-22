//! 변환·마무리 도구: 이미지↔PDF, 텍스트, 빈 쪽 감지, 모아찍기, 숨은 요소 점검.
use crate::compose::{compose_pages, ComposeOpts};
use crate::error::{Error, Result};
use crate::imagepdf::{write_image_pdf, ImgPage};
use crate::qpdf;
use crate::render::{encode, Fmt, RenderOpts};
use crate::rt::pdfium;
use crate::session::Session;
use crate::split::{sanitize_name, unique_path};
use crate::types::*;
use image::DynamicImage;
use pdfium_render::prelude::*;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PaperSize {
    Fit,
    A4,
    Letter,
    Same,
}

fn flatten_to_rgb(img: DynamicImage) -> DynamicImage {
    // 투명 배경은 흰색으로 합성
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let mut out = image::RgbImage::new(w, h);
    for (x, y, p) in rgba.enumerate_pixels() {
        let a = p[3] as f32 / 255.0;
        let m = |c: u8| (c as f32 * a + 255.0 * (1.0 - a)).round() as u8;
        out.put_pixel(x, y, image::Rgb([m(p[0]), m(p[1]), m(p[2])]));
    }
    DynamicImage::ImageRgb8(out)
}

impl Session {
    pub fn images_to_document(&mut self, paths: &[PathBuf], size: PaperSize, margin_pt: f32, name: &str) -> Result<DocState> {
        if paths.is_empty() {
            return Err(Error::invalid("변환할 이미지를 고르세요"));
        }
        let mut pages = vec![];
        for p in paths {
            let raw = std::fs::read(p)?;
            let img = flatten_to_rgb(image::load_from_memory(&raw).map_err(|_| Error::invalid(format!("이미지를 열 수 없습니다: {}", p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default())))?);
            let (wpx, hpx) = (img.width(), img.height());
            let jpeg = encode(&img, Fmt::Jpg, 90)?;
            let (w_pt, h_pt, place) = match size {
                PaperSize::Fit | PaperSize::Same => {
                    let (w, h) = (wpx as f32 * 72.0 / 150.0, hpx as f32 * 72.0 / 150.0);
                    (w + 2.0 * margin_pt, h + 2.0 * margin_pt, Some((margin_pt, margin_pt, w, h)))
                }
                PaperSize::A4 | PaperSize::Letter => {
                    let (pw, ph) = if size == PaperSize::A4 { (595.28, 841.89) } else { (612.0, 792.0) };
                    let (pw, ph) = if wpx > hpx { (ph, pw) } else { (pw, ph) };
                    let (aw, ah) = (pw - 2.0 * margin_pt, ph - 2.0 * margin_pt);
                    let s = (aw / wpx as f32).min(ah / hpx as f32);
                    let (w, h) = (wpx as f32 * s, hpx as f32 * s);
                    (pw, ph, Some(((pw - w) / 2.0, (ph - h) / 2.0, w, h)))
                }
            };
            pages.push(ImgPage { jpeg, w_px: wpx, h_px: hpx, gray: false, w_pt, h_pt, words: vec![], place });
        }
        let bytes = write_image_pdf(&pages);
        self.open_bytes(name, bytes, None)
    }

    pub fn doc_to_images(&self, doc: u32, ids: Option<&[u64]>, dir: &Path, fmt: Fmt, dpi: u32) -> Result<Vec<String>> {
        let pages = self.pages_for_save(doc, ids)?;
        let base = sanitize_name(Path::new(&self.doc(doc)?.name).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default().as_str());
        let width = pages.len().to_string().len().max(3);
        let ext = if fmt == Fmt::Png { "png" } else { "jpg" };
        let mut out = vec![];
        for (i, p) in pages.iter().enumerate() {
            let o = RenderOpts { width_px: None, scale: Some(dpi.clamp(36, 600) as f32 / 72.0), fmt, quality: 92, overlays: true };
            let img = self.render_entry(p, &o)?;
            let bytes = encode(&img, fmt, 92)?;
            let path = unique_path(dir, &format!("{base}_{:0width$}.{ext}", i + 1));
            std::fs::write(&path, bytes)?;
            out.push(path.display().to_string());
        }
        Ok(out)
    }

    /// PowerPoint에 넣을 쪽 그림과 (폭, 높이)pt
    pub fn page_images(&self, doc: u32, dir: &Path) -> Result<(Vec<std::path::PathBuf>, Vec<(f32, f32)>)> {
        const DPI: u32 = 150;
        let files: Vec<std::path::PathBuf> = self.doc_to_images(doc, None, dir, Fmt::Png, DPI)?.into_iter().map(Into::into).collect();
        let sizes = files
            .iter()
            .map(|f| image::image_dimensions(f).map(|(w, h)| (w as f32 * 72.0 / DPI as f32, h as f32 * 72.0 / DPI as f32)))
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok((files, sizes))
    }

    pub fn doc_to_text(&self, doc: u32, ids: Option<&[u64]>) -> Result<(String, usize)> {
        let pages = self.pages_for_save(doc, ids)?;
        let mut out = String::new();
        let mut none = 0;
        for (i, p) in pages.iter().enumerate() {
            match self.page_chars(p)? {
                Some(pc) if pc.has_text() => {
                    let t = pc.string().replace("\r\n", "\n");
                    out.push_str(t.trim_end());
                }
                _ => none += 1,
            }
            if i + 1 < pages.len() {
                out.push_str("\n\n");
            }
        }
        Ok((out, none))
    }

    /// 거의 비어 있는 쪽(글자·그림이 거의 없음). 스캔 쪽의 점 노이즈는 임계값으로 흡수한다.
    pub fn blank_detect(&self, doc: u32, ink_threshold: f32) -> Result<Vec<u64>> {
        let d = self.doc(doc)?;
        let mut out = vec![];
        for p in d.pages.iter().filter(|p| !p.deleted) {
            let mut p2 = p.clone();
            p2.adjust = None;
            let img = self.render_entry(&p2, &RenderOpts { width_px: Some(500), scale: None, fmt: Fmt::Png, quality: 70, overlays: false })?;
            let g = img.to_luma8();
            let (w, h) = g.dimensions();
            let (bx, by) = ((w as f32 * 0.02) as u32, (h as f32 * 0.02) as u32); // 가장자리 그림자 무시
            let mut ink = 0u64;
            let mut tot = 0u64;
            for y in by..h.saturating_sub(by) {
                for x in bx..w.saturating_sub(bx) {
                    tot += 1;
                    if g.get_pixel(x, y)[0] < 170 {
                        ink += 1;
                    }
                }
            }
            if tot > 0 && (ink as f32 / tot as f32) < ink_threshold {
                out.push(p.id);
            }
        }
        Ok(out)
    }

    pub fn nup_document(&mut self, doc: u32, ids: Option<&[u64]>, cols: u8, rows: u8, size: PaperSize, landscape: bool, name: &str) -> Result<DocState> {
        if cols == 0 || rows == 0 || cols > 6 || rows > 6 {
            return Err(Error::invalid("가로·세로 칸은 1~6이어야 합니다"));
        }
        let pages = self.pages_for_save(doc, ids)?;
        let first_size = crate::render::display_size(&pages[0]);
        let (mut pw, mut ph) = match size {
            PaperSize::Letter => (612.0_f32, 792.0_f32),
            PaperSize::Same => first_size,
            _ => (595.28, 841.89),
        };
        if landscape != (pw > ph) {
            std::mem::swap(&mut pw, &mut ph);
        }
        let paper = PdfPagePaperSize::Custom(PdfPoints::new(pw), PdfPoints::new(ph));
        let refs: Vec<&Page> = pages.iter().collect();
        let (composed, _w) = compose_pages(self, &refs, &ComposeOpts::default())?;
        let bytes = {
            let tiled = composed.pages().tile_into_new_document(rows, cols, paper)?;
            tiled.save_to_bytes()?
        };
        self.open_bytes(name, bytes, None)
    }

    pub fn inspect_hidden_doc(&self, doc: u32) -> Result<HiddenReport> {
        let d = self.doc(doc)?;
        for p in &d.pages {
            if let PageSrc::Source { source, .. } = p.src {
                if let Some(s) = self.sources.get(&source) {
                    return inspect_hidden_bytes((*s.bytes).clone(), s.password.as_deref());
                }
            }
        }
        Ok(HiddenReport::default())
    }
}

pub fn inspect_hidden_bytes(bytes: Vec<u8>, password: Option<&str>) -> Result<HiddenReport> {
    let doc = pdfium()?.load_pdf_from_byte_vec(bytes.clone(), password)?;
    let mut r = HiddenReport { encrypted: password.is_some(), ..Default::default() };
    for t in doc.metadata().iter() {
        if !t.value().trim().is_empty() {
            r.metadata.push(format!("{:?}", t.tag_type()));
        }
    }
    r.attachments = doc.attachments().len() as usize;
    r.bookmarks = doc.bookmarks().iter().count();
    for i in 0..doc.pages().len() {
        let pg = doc.pages().get(i)?;
        r.annotations += pg.annotations().len() as usize;
    }
    // 구조 문자열 검사(JavaScript·OpenAction·XMP)는 qpdf로 압축을 푼 뒤 본다. 없으면 원본 바이트만 본다.
    let hay: Vec<u8> = if qpdf::available() {
        let tmp = qpdf::TempFile::new("insp");
        tmp.write(&bytes)?;
        qpdf::qdf_bytes(tmp.path(), password).unwrap_or(bytes)
    } else {
        bytes
    };
    let has = |needle: &[u8]| hay.windows(needle.len()).any(|w| w == needle);
    r.has_javascript = has(b"/JavaScript") || has(b"/JS ") || has(b"/JS(") || has(b"/JS<");
    r.has_open_action = has(b"/OpenAction");
    r.has_xmp_metadata = has(b"/Metadata") && has(b"x:xmpmeta");
    Ok(r)
}
