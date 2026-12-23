//! 저장: 일반(PDFium 가져오기 + 오버레이) / 안전(이미지만으로 된 새 PDF) / 압축 / 암호.
use crate::compose::{compose_pages, ComposeOpts, Composer};
use crate::error::{Error, Result};
use crate::imagepdf::{write_image_pdf, ImgPage};
use crate::qpdf;
use crate::render::{apply_adjust, display_size, encode, Fmt};
use crate::session::Session;
use crate::text::verify_pdf_bytes;
use crate::types::*;
use image::DynamicImage;
use pdfium_render::prelude::*;
use std::path::Path;

pub struct Built {
    pub bytes: Vec<u8>,
    pub mode: &'static str,
    pub verify: Option<VerifyReport>,
    pub warnings: Vec<String>,
    pub pages: usize,
}

impl Session {
    /// 저장 대상 쪽(삭제 제외, 문서 순서)
    pub fn pages_for_save(&self, doc: u32, ids: Option<&[u64]>) -> Result<Vec<Page>> {
        let d = self.doc(doc)?;
        if let Some(list) = ids {
            for i in list {
                if !d.pages.iter().any(|p| p.id == *i) {
                    return Err(Error::no_page(*i));
                }
            }
        }
        let v: Vec<Page> = d.pages.iter().filter(|p| !p.deleted && ids.map(|l| l.contains(&p.id)).unwrap_or(true)).cloned().collect();
        if v.is_empty() {
            return Err(Error::invalid("저장할 쪽이 없습니다"));
        }
        Ok(v)
    }

    /// 가림상자 아래에 있던 글자들(저장 결과에 남았는지 검사하려고)
    pub fn secrets_under_masks(&self, pages: &[Page]) -> Result<Vec<String>> {
        let mut out = vec![];
        for p in pages {
            let masks: Vec<Rect> = p.overlays.iter().filter(|o| o.is_mask()).map(|o| o.rect()).collect();
            if masks.is_empty() {
                continue;
            }
            let Some(pc) = self.page_chars(p)? else { continue };
            for m in &masks {
                let mut s = String::new();
                for (c, r) in pc.chars.iter().zip(&pc.rects) {
                    if let Some(r) = r {
                        let (cx, cy) = r.center();
                        if cx >= m.x && cx <= m.right() && cy >= m.y && cy <= m.bottom() && !c.is_whitespace() {
                            s.push(*c);
                        }
                    }
                }
                if !s.is_empty() {
                    out.push(s);
                }
            }
        }
        Ok(out)
    }

    fn render_composed_page(doc: &PdfDocument<'static>, idx: i32, dpi: u32, adjust: Option<&Adjust>) -> Result<(DynamicImage, f32, f32)> {
        let pg = doc.pages().get(idx)?;
        let (w_pt, h_pt) = (pg.width().value, pg.height().value);
        let s = dpi as f32 / 72.0;
        let (wp, hp) = ((w_pt * s).round().max(1.0) as u32, (h_pt * s).round().max(1.0) as u32);
        if wp > 16000 || hp > 16000 || (wp as u64 * hp as u64) > 150_000_000 {
            return Err(Error::new("TOO_LARGE", "이 쪽은 해상도를 낮춰야 저장할 수 있습니다"));
        }
        let cfg = PdfRenderConfig::new().set_target_size(wp as i32, hp as i32).set_clear_color(PdfColor::WHITE).render_form_data(true);
        let mut img = pg.render_with_config(&cfg)?.as_image()?;
        if let Some(a) = adjust {
            let mut rgba = img.to_rgba8();
            apply_adjust(&mut rgba, a);
            img = DynamicImage::ImageRgba8(rgba);
        }
        Ok((img, w_pt, h_pt))
    }

    /// "그림으로 변환" 압축은 글자 유지 방식도 만들어 보고 더 작은 쪽을 저장한다(글자 위주 문서는 그림으로 바꾸면 커진다).
    /// 가림상자가 있거나 안전 저장을 직접 고른 경우에는 비교하지 않는다.
    pub fn build_pdf(&self, doc: u32, opts: &SaveOptions, ids: Option<&[u64]>, progress: &dyn Fn(usize, usize)) -> Result<Built> {
        let built = self.build_once(doc, opts, ids, progress)?;
        let Compress::Image { image_dpi, jpeg_quality } = opts.compress else { return Ok(built) };
        let masked = self.pages_for_save(doc, ids)?.iter().any(|p| p.overlays.iter().any(|o| o.is_mask()));
        if masked || !matches!(opts.mode, SaveMode::Auto) {
            return Ok(built);
        }
        let keep = SaveOptions { compress: Compress::Named(CompressName::Lossless), dpi: image_dpi, jpeg_quality, ..opts.clone() };
        let mut text = self.build_once(doc, &keep, ids, &|_, _| {})?;
        if text.bytes.len() > built.bytes.len() {
            return Ok(built);
        }
        text.warnings.push("그림으로 바꾸면 더 커져서 글자를 유지하는 방식으로 저장했습니다".into());
        Ok(text)
    }

    fn build_once(&self, doc: u32, opts: &SaveOptions, ids: Option<&[u64]>, progress: &dyn Fn(usize, usize)) -> Result<Built> {
        let pages = self.pages_for_save(doc, ids)?;
        let has_mask = pages.iter().any(|p| p.overlays.iter().any(|o| o.is_mask()));
        let img_compress = matches!(opts.compress, Compress::Image { .. });
        let mut dpi = opts.dpi.clamp(72, 600);
        let mut quality = opts.jpeg_quality.clamp(10, 100);
        if let Compress::Image { image_dpi, jpeg_quality } = &opts.compress {
            dpi = (*image_dpi).clamp(50, 600);
            quality = (*jpeg_quality).clamp(10, 100);
        }
        let safe = match opts.mode {
            SaveMode::SafeImage => true,
            SaveMode::Auto => has_mask || img_compress,
            SaveMode::Normal => {
                if has_mask {
                    return Err(Error::invalid("가림상자가 있는 문서는 안전 방식(이미지로 저장)으로만 저장할 수 있습니다"));
                }
                img_compress
            }
        };
        let total = pages.len();
        let mut ocr_skipped = 0usize;
        let mut warnings: Vec<String> = vec![];
        let start = opts.page_numbers.as_ref().map(|n| n.start_at).unwrap_or(1);

        let (mut bytes, verify) = if safe {
            let copts = ComposeOpts { flatten_forms: opts.flatten_forms && !opts.strip_annotations, strip_annotations: opts.strip_annotations, watermark: opts.watermark.as_ref(), page_numbers: opts.page_numbers.as_ref() };
            let mut c = Composer::new(self, &pages.iter().collect::<Vec<_>>(), &copts)?;
            let mut imgs: Vec<ImgPage> = vec![];
            let all: Vec<&Page> = pages.iter().collect();
            for (i, p) in pages.iter().enumerate() {
                c.preload(&all[i..], false)?;
                c.append(p, &copts, (start + i as i64, total))?;
                let idx = (i as u32) as _;
                let (img, w_pt, h_pt) = Self::render_composed_page(&c.doc, idx, dpi, p.adjust.as_ref())?;
                let gray = p.adjust.map(|a| a.grayscale || a.threshold).unwrap_or(false);
                let (jpeg, wpx, hpx) = if gray {
                    let g = img.to_luma8();
                    let (w, h) = g.dimensions();
                    let mut out = vec![];
                    DynamicImage::ImageLuma8(g).write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality))?;
                    (out, w, h)
                } else {
                    let (w, h) = (img.width(), img.height());
                    (encode(&img, Fmt::Jpg, quality)?, w, h)
                };
                // 가림상자가 있는 쪽에는 인식한 글자 층을 넣지 않는다(가린 글자가 남지 않게)
                let masked = p.overlays.iter().any(|o| o.is_mask());
                if masked && p.ocr.is_some() {
                    ocr_skipped += 1;
                }
                let words = if masked { vec![] } else { crate::ocr::display_words(p) };
                imgs.push(ImgPage { jpeg, w_px: wpx, h_px: hpx, gray, w_pt, h_pt, words, place: None });
                // 이미 이미지로 만들었으니 조립용 문서의 쪽은 메모리 절약을 위해 그대로 둔다(문서는 곧 버려짐)
                progress(i + 1, total);
            }
            warnings.extend(c.warnings.clone());
            if ocr_skipped > 0 {
                warnings.push(format!("가림상자가 있는 {ocr_skipped}쪽에는 인식한 글자 층을 넣지 않았습니다"));
            }
            let out = write_image_pdf(&imgs);
            let verify = if has_mask {
                let secrets = self.secrets_under_masks(&pages)?;
                Some(verify_pdf_bytes(out.clone(), None, &secrets)?)
            } else {
                None
            };
            (out, verify)
        } else {
            let copts = ComposeOpts { flatten_forms: opts.flatten_forms && !opts.strip_annotations, strip_annotations: opts.strip_hidden || opts.strip_annotations, watermark: opts.watermark.as_ref(), page_numbers: opts.page_numbers.as_ref() };
            let mut c = Composer::new(self, &pages.iter().collect::<Vec<_>>(), &copts)?;
            let all: Vec<&Page> = pages.iter().collect();
            for (i, p) in pages.iter().enumerate() {
                if let Some(a) = &p.adjust {
                    let mut p2 = p.clone();
                    p2.adjust = None;
                    let (tmp, _w) = compose_pages(self, &[&p2], &copts_single(&copts))?;
                    let (img, w_pt, h_pt) = Self::render_composed_page(&tmp, 0, dpi, Some(a))?;
                    c.append_raster(&encode(&img, Fmt::Jpg, quality)?, w_pt, h_pt)?;
                } else {
                    c.preload(&all[i..], true)?;
                    c.append(p, &copts, (start + i as i64, total))?;
                }
                progress(i + 1, total);
            }
            warnings.extend(c.warnings.clone());
            let out = add_ocr_layers(c.doc.save_to_bytes()?, &pages, &mut warnings)?;
            (out, None)
        };
        let mode = if safe { "safe_image" } else { "normal" };

        // 문서 정보(제목·작성자 등)는 숨은 요소 제거와 같이 쓰면 무시한다(정리가 우선)
        if let Some(info) = &opts.info {
            if !opts.strip_hidden {
                match crate::docmgmt::append_info(bytes.clone(), info) {
                    Ok(b) => bytes = b,
                    Err(e) => warnings.push(format!("문서 정보를 넣지 못했습니다: {}", e.message)),
                }
            }
        }
        if let Some(st) = &opts.stamp {
            if qpdf::available() {
                let other = std::fs::read(&st.path).map_err(|e| Error::invalid(format!("겹칠 PDF를 읽을 수 없습니다: {e}")))?;
                let o = qpdf::TempFile::new("stamp-other");
                o.write(&other)?;
                let page = st.page.max(1);
                bytes = qpdf_pipe(&bytes, |i, out| qpdf::stamp(i, o.path(), out, page, st.under, st.first_only))?;
            } else {
                warnings.push("qpdf가 없어 다른 PDF를 겹치지 못했습니다".into());
            }
        }

        // 평면화·숨은 요소 제거 때는 qpdf를 한 번 거쳐 어디에서도 참조되지 않는 객체(예: 평면화된 양식 값)를 파일에서 없앤다
        if (matches!(opts.compress, Compress::Named(CompressName::Lossless)) || opts.flatten_forms || opts.strip_hidden || opts.strip_annotations || opts.info.is_some()) && !safe {
            if qpdf::available() {
                bytes = qpdf_pipe(&bytes, |i, o| qpdf::optimize(i, o))?;
            } else {
                warnings.push("qpdf가 없어 용량 최적화·미사용 객체 정리를 건너뛰었습니다".into());
            }
        }
        if let Some(pm) = &opts.permissions {
            let (user, owner) = opts.password.as_ref().map(|p| (p.user.clone(), p.owner.clone())).unwrap_or_default();
            if owner.trim().is_empty() {
                return Err(Error::invalid("권한을 제한하려면 권한 암호(소유자 암호)를 입력하세요"));
            }
            bytes = qpdf_pipe(&bytes, |i, o| qpdf::encrypt_perms(i, o, &user, &owner, pm.allow_print, pm.allow_copy, pm.allow_edit))?;
        } else if let Some(pw) = &opts.password {
            if pw.user.is_empty() {
                return Err(Error::invalid("열기 암호를 입력하세요"));
            }
            bytes = qpdf_pipe(&bytes, |i, o| qpdf::encrypt(i, o, &pw.user, &pw.owner))?;
        }
        Ok(Built { bytes, mode, verify, warnings, pages: total })
    }

    pub fn save_document(&self, doc: u32, path: &Path, opts: &SaveOptions, ids: Option<&[u64]>, progress: &dyn Fn(usize, usize)) -> Result<SaveResult> {
        if self.is_open_source_path(path) {
            return Err(Error::new("WOULD_OVERWRITE_SOURCE", "열려 있는 원본 파일에는 덮어쓸 수 없습니다. 다른 이름으로 저장하세요."));
        }
        let original_bytes = self.doc(doc)?.path.as_ref().and_then(|p| std::fs::metadata(p).ok()).map(|m| m.len());
        let b = self.build_pdf(doc, opts, ids, progress)?;
        write_atomic(path, &b.bytes)?;
        Ok(SaveResult { path: path.display().to_string(), pages: b.pages, bytes: b.bytes.len() as u64, original_bytes, mode: b.mode.to_string(), verify: b.verify, warnings: b.warnings })
    }
}

/// 문서에 적용한 OCR 단어를 보이지 않는 글자 층으로 원본 쪽 위에 얹는다(qpdf 겹치기). 적용한 쪽이 없으면 그대로 돌려준다.
fn add_ocr_layers(bytes: Vec<u8>, pages: &[Page], warnings: &mut Vec<String>) -> Result<Vec<u8>> {
    let layers: Vec<(f32, f32, Vec<crate::imagepdf::TextWord>)> = pages
        .iter()
        .map(|p| {
            let (w, h) = display_size(p);
            (w, h, crate::ocr::display_words(p))
        })
        .collect();
    if layers.iter().all(|l| l.2.is_empty()) {
        return Ok(bytes);
    }
    if !qpdf::available() {
        warnings.push("qpdf가 없어 인식한 글자 층을 넣지 못했습니다".into());
        return Ok(bytes);
    }
    let layer = crate::imagepdf::write_text_layer_pdf(&layers);
    let l = qpdf::TempFile::new("ocr-layer");
    l.write(&layer)?;
    qpdf_pipe(&bytes, |i, o| qpdf::overlay(i, l.path(), o))
}

fn copts_single<'a>(o: &ComposeOpts<'a>) -> ComposeOpts<'a> {
    ComposeOpts { flatten_forms: o.flatten_forms, strip_annotations: o.strip_annotations, watermark: o.watermark, page_numbers: None }
}

pub fn qpdf_pipe(input: &[u8], f: impl FnOnce(&Path, &Path) -> Result<()>) -> Result<Vec<u8>> {
    let a = qpdf::TempFile::new("pipe-in");
    let b = qpdf::TempFile::new("pipe-out");
    a.write(input)?;
    f(a.path(), b.path())?;
    b.read()
}

/// 같은 폴더의 임시 이름에 쓴 뒤 이름을 바꿔 저장(쓰다 끊겨도 반쪽 파일이 남지 않게)
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let tmp = path.with_extension("modupdf-part");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        Error::io(e)
    })
}

pub fn estimate_display(p: &Page) -> (f32, f32) {
    display_size(p)
}
