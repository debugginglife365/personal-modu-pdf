//! 쪽 목록(원본 쪽 + 회전 + 자르기 + 오버레이 + 워터마크 + 쪽 번호)을 새 PDFium 문서로 조립한다.
use crate::error::{Error, Result};
use crate::fonts;
use crate::rt::pdfium;
use crate::session::Session;
use crate::types::*;
use pdfium_render::prelude::*;
use std::collections::{BTreeSet, HashMap};

pub struct ComposeOpts<'a> {
    pub flatten_forms: bool,
    pub strip_annotations: bool,
    pub watermark: Option<&'a Watermark>,
    pub page_numbers: Option<&'a PageNumbers>,
}

impl Default for ComposeOpts<'_> {
    fn default() -> Self {
        ComposeOpts { flatten_forms: false, strip_annotations: false, watermark: None, page_numbers: None }
    }
}

pub fn parse_color(s: &str, alpha: f32) -> PdfColor {
    let h = s.trim_start_matches('#');
    let v = |i: usize| u8::from_str_radix(h.get(i..i + 2).unwrap_or("00"), 16).unwrap_or(0);
    let a = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
    if h.len() >= 6 {
        PdfColor::new(v(0), v(2), v(4), a)
    } else {
        PdfColor::new(0, 0, 0, a)
    }
}

/// 기본 쪽 표시 좌표(pt, 왼쪽 위 원점) → 원본 사용자 공간 좌표 변환
#[derive(Clone, Copy)]
struct Frame {
    x0: f32,
    y0: f32,
    uw: f32,
    uh: f32,
    r0: u16,
    dw: f32,
    dh: f32,
}

impl Frame {
    fn map(&self, dx: f32, dy: f32) -> (f32, f32) {
        let u = dx / self.dw;
        let v = dy / self.dh;
        let (a, b) = match self.r0 {
            90 => (v, 1.0 - u),
            180 => (1.0 - u, 1.0 - v),
            270 => (1.0 - v, u),
            _ => (u, v),
        };
        (self.x0 + a * self.uw, self.y0 + (1.0 - b) * self.uh)
    }
    fn map_rect(&self, r: &Rect) -> (f32, f32, f32, f32) {
        let (x1, y1) = self.map(r.x * self.dw, r.y * self.dh);
        let (x2, y2) = self.map(r.right() * self.dw, r.bottom() * self.dh);
        (x1.min(x2), y1.min(y2), x1.max(x2), y1.max(y2)) // left, bottom, right, top
    }
    fn matrix(&self, p0: (f32, f32), px: (f32, f32), py: (f32, f32)) -> PdfMatrix {
        let a = self.map(p0.0, p0.1);
        let b = self.map(px.0, px.1);
        let c = self.map(py.0, py.1);
        PdfMatrix::new(b.0 - a.0, b.1 - a.1, c.0 - a.0, c.1 - a.1, a.0, a.1)
    }
}

fn rot_from_deg(d: u16) -> PdfPageRenderRotation {
    match d % 360 {
        90 => PdfPageRenderRotation::Degrees90,
        180 => PdfPageRenderRotation::Degrees180,
        270 => PdfPageRenderRotation::Degrees270,
        _ => PdfPageRenderRotation::None,
    }
}
pub fn rot_to_deg(r: PdfPageRenderRotation) -> u16 {
    match r {
        PdfPageRenderRotation::Degrees90 => 90,
        PdfPageRenderRotation::Degrees180 => 180,
        PdfPageRenderRotation::Degrees270 => 270,
        _ => 0,
    }
}

pub struct Composer<'s> {
    pub sess: &'s Session,
    pub doc: PdfDocument<'static>,
    fonts: [Option<PdfFontToken>; 2],
    imgs: HashMap<u32, image::DynamicImage>,
    pub warnings: Vec<String>,
    font_warned: bool,
    /// 이번에 써 넣을 글자 전부(글꼴은 이 글자만 담는다)
    chars: BTreeSet<char>,
    /// 끝낸 쪽 수. 문서의 쪽 수가 이보다 많으면 그 뒤는 미리 복사해 둔 원본 쪽이다.
    done: usize,
}

impl<'s> Composer<'s> {
    pub fn new(sess: &'s Session, pages: &[&Page], opts: &ComposeOpts) -> Result<Self> {
        let doc = pdfium()?.create_new_pdf()?;
        Ok(Composer { sess, doc, fonts: [None, None], imgs: HashMap::new(), warnings: vec![], font_warned: false, chars: used_chars(pages, opts), done: 0 })
    }

    fn font(&mut self, bold: bool) -> Result<PdfFontToken> {
        let k = bold as usize;
        if let Some(t) = self.fonts[k] {
            return Ok(t);
        }
        let t = match fonts::korean(bold) {
            Some(f) => {
                let small = fonts::subset(&f.bytes, &self.chars);
                self.doc.fonts_mut().load_true_type_from_bytes(small.as_deref().unwrap_or(&f.bytes), true)?
            }
            None => {
                if !self.font_warned {
                    self.warnings.push("한글 글꼴을 찾지 못해 영문 기본 글꼴로 넣었습니다(한글은 깨질 수 있음)".into());
                    self.font_warned = true;
                }
                if bold {
                    self.doc.fonts_mut().helvetica_bold()
                } else {
                    self.doc.fonts_mut().helvetica()
                }
            }
        };
        self.fonts[k] = Some(t);
        Ok(t)
    }

    /// 같은 원본에서 이어지는 쪽을 한 번에 복사한다. 한 장씩 복사하면 PDFium이 함께 쓰던 글꼴·그림을
    /// 쪽마다 새로 담아 파일이 몇 배로 커진다. `skip_adjusted`: 보정 쪽은 그림으로 따로 넣으므로 묶지 않는다.
    pub fn preload(&mut self, rest: &[&Page], skip_adjusted: bool) -> Result<()> {
        if self.doc.pages().len() as usize > self.done {
            return Ok(());
        }
        let mut source = None;
        let mut list: Vec<u32> = vec![];
        let mut seen = std::collections::HashSet::new();
        for p in rest {
            let PageSrc::Source { source: id, page } = p.src else { break };
            // 같은 쪽이 두 번 나오면 내용이 공유돼 한쪽 편집이 번질 수 있어 묶음을 끊는다
            if (skip_adjusted && p.adjust.is_some()) || *source.get_or_insert(id) != id || !seen.insert(page) {
                break;
            }
            list.push(page as u32 + 1);
        }
        let Some(id) = source else { return Ok(()) };
        let src = self.sess.sources.get(&id).ok_or_else(|| Error::internal("원본 파일이 닫혔습니다"))?;
        let range = list.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(",");
        let at = self.doc.pages().len();
        self.doc.pages_mut().copy_pages_from_document(&src.doc, &range, at)?;
        Ok(())
    }

    pub fn page_count(&self) -> usize {
        self.doc.pages().len() as usize
    }

    /// 쪽 하나를 끝에 붙인다. `number`는 (표시 번호, 전체 쪽 수).
    pub fn append(&mut self, page: &Page, opts: &ComposeOpts, number: (i64, usize)) -> Result<()> {
        self.preload(&[page], false)?;
        let idx = self.done as _;
        if (self.doc.pages().len() as usize) <= self.done {
            if let PageSrc::Blank { w_pt, h_pt } = page.src {
                self.doc.pages_mut().create_page_at_end(PdfPagePaperSize::Custom(PdfPoints::new(w_pt), PdfPoints::new(h_pt)))?;
            }
        }
        let mut p = self.doc.pages().get(idx)?;
        if opts.strip_annotations {
            loop {
                let n = p.annotations().len();
                if n == 0 {
                    break;
                }
                let a = p.annotations_mut().get(n - 1)?;
                p.annotations_mut().delete_annotation(a)?;
            }
        } else if opts.flatten_forms {
            p.flatten()?;
            // flatten()은 쪽을 닫고 다시 여는데 하위 객체(여백·그림 객체·주석)는 닫힌 옛 쪽을 계속 가리킨다(pdfium-render 0.9.7).
            // 그대로 쓰면 해제된 메모리를 읽고 써서 드물게 죽으므로 쪽을 새로 가져온다.
            drop(p);
            p = self.doc.pages().get(idx)?;
        }
        if opts.strip_annotations && opts.flatten_forms {
            // 주석을 지우면 양식 값도 사라지므로 평면화를 먼저 해야 한다. 호출자가 둘을 같이 주지 않도록 한다.
        }
        let r0 = rot_to_deg(p.rotation().unwrap_or(PdfPageRenderRotation::None));
        let dw = p.width().value;
        let dh = p.height().value;
        let (uw, uh) = if r0 % 180 == 90 { (dh, dw) } else { (dw, dh) };
        let bb = p.boundaries().bounding().map(|b| b.bounds).ok();
        let (x0, y0) = bb.map(|b| (b.left().value, b.bottom().value)).unwrap_or((0.0, 0.0));
        let fr = Frame { x0, y0, uw, uh, r0, dw, dh };

        for o in &page.overlays {
            self.draw_overlay(&mut p, &fr, o)?;
        }
        if let Some(w) = opts.watermark {
            self.draw_watermark(&mut p, &fr, w)?;
        }
        if let Some(n) = opts.page_numbers {
            self.draw_page_number(&mut p, &fr, n, number)?;
        }
        if let Some(c) = &page.crop {
            let r = Rect { x: c.l, y: c.t, w: 1.0 - c.l - c.r, h: 1.0 - c.t - c.b };
            let (l, b, rr, t) = fr.map_rect(&r);
            p.boundaries_mut().set_crop(PdfRect::new_from_values(b, l, t, rr))?;
        }
        p.set_rotation(rot_from_deg((r0 + page.rot) % 360));
        self.done += 1;
        Ok(())
    }

    /// 이미지(JPEG) 한 장짜리 쪽을 끝에 붙인다(보정·이미지 압축 쪽용)
    pub fn append_raster(&mut self, jpeg: &[u8], w_pt: f32, h_pt: f32) -> Result<()> {
        let mut p = self.doc.pages_mut().create_page_at_end(PdfPagePaperSize::Custom(PdfPoints::new(w_pt), PdfPoints::new(h_pt)))?;
        let mut obj = PdfPageImageObject::new_from_jpeg_reader(&self.doc, std::io::Cursor::new(jpeg.to_vec()))?;
        obj.apply_matrix(PdfMatrix::new(w_pt, 0.0, 0.0, h_pt, 0.0, 0.0))?;
        p.objects_mut().add_image_object(obj)?;
        self.done += 1;
        Ok(())
    }

    fn draw_overlay(&mut self, p: &mut PdfPage<'static>, fr: &Frame, o: &Overlay) -> Result<()> {
        match o {
            // 모자이크: 불투명한 두 회색 바둑판(글자가 비치지 않는다)
            Overlay::Mask { rect, color, .. } if color == "mosaic" => {
                self.rect_obj(p, fr, rect, parse_color("#8d8d92", 1.0))?;
                let (rw, rh) = (rect.w * fr.dw, rect.h * fr.dh);
                let cell = 5.25_f32.max(rw / 40.0).max(rh / 40.0);
                let (nx, ny) = ((rw / cell).ceil() as i32, (rh / cell).ceil() as i32);
                for j in 0..ny {
                    for i in 0..nx {
                        if (i + j) % 2 == 1 {
                            let x0 = i as f32 * cell;
                            let y0 = j as f32 * cell;
                            let cr = Rect { x: rect.x + x0 / fr.dw, y: rect.y + y0 / fr.dh, w: (cell.min(rw - x0)) / fr.dw, h: (cell.min(rh - y0)) / fr.dh };
                            self.rect_obj(p, fr, &cr, parse_color("#c2c2c6", 1.0))?;
                        }
                    }
                }
                Ok(())
            }
            Overlay::Mask { rect, color, .. } => self.rect_obj(p, fr, rect, parse_color(color, 1.0)),
            Overlay::Highlight { rect, color, opacity, .. } => self.rect_obj(p, fr, rect, parse_color(color, *opacity)),
            Overlay::Check { rect, color, .. } => {
                let col = parse_color(color, 1.0);
                let rw = rect.w * fr.dw;
                let rh = rect.h * fr.dh;
                let (rx, ry) = (rect.x * fr.dw, rect.y * fr.dh);
                let pt = |nx: f32, ny: f32| fr.map(rx + nx * rw, ry + ny * rh);
                let w = (rw.min(rh) * 0.09).max(0.8);
                let a = pt(0.14, 0.55);
                let b = pt(0.40, 0.84);
                let c = pt(0.86, 0.18);
                let mut path = PdfPagePathObject::new(&self.doc, PdfPoints::new(a.0), PdfPoints::new(a.1), Some(col), Some(PdfPoints::new(w)), None)?;
                path.line_to(PdfPoints::new(b.0), PdfPoints::new(b.1))?;
                path.line_to(PdfPoints::new(c.0), PdfPoints::new(c.1))?;
                p.objects_mut().add_path_object(path)?;
                Ok(())
            }
            Overlay::Image { rect, image_id, opacity, .. } => {
                if !self.imgs.contains_key(image_id) {
                    let mut rgba = self.sess.image_rgba(*image_id)?;
                    if *opacity < 0.999 {
                        for px in rgba.pixels_mut() {
                            px[3] = (px[3] as f32 * opacity.clamp(0.0, 1.0)) as u8;
                        }
                    }
                    self.imgs.insert(*image_id, image::DynamicImage::ImageRgba8(rgba));
                }
                let img = &self.imgs[image_id];
                let mut obj = PdfPageImageObject::new(&self.doc, img)?;
                let (rx, ry, rw, rh) = (rect.x * fr.dw, rect.y * fr.dh, rect.w * fr.dw, rect.h * fr.dh);
                let m = fr.matrix((rx, ry + rh), (rx + rw, ry + rh), (rx, ry));
                obj.apply_matrix(m)?;
                p.objects_mut().add_image_object(obj)?;
                Ok(())
            }
            Overlay::Text { rect, text, font_size_pt, color, bold, align, .. } => {
                let size = (*font_size_pt).clamp(2.0, 400.0);
                let rw = rect.w * fr.dw;
                let (rx, ry) = (rect.x * fr.dw, rect.y * fr.dh);
                let lines = fonts::wrap(text, size, *bold, rw.max(size));
                let lh = size * 1.25;
                let col = parse_color(color, 1.0);
                for (i, line) in lines.iter().enumerate() {
                    if line.is_empty() {
                        continue;
                    }
                    let lw = fonts::text_width(line, size, *bold);
                    let ox = match align {
                        Align::Left => 0.0,
                        Align::Center => (rw - lw) / 2.0,
                        Align::Right => rw - lw,
                    };
                    self.text_line(p, fr, line, (rx + ox, ry + size * 0.92 + i as f32 * lh), size, *bold, col, 0.0)?;
                }
                Ok(())
            }
        }
    }

    fn rect_obj(&mut self, p: &mut PdfPage<'static>, fr: &Frame, rect: &Rect, col: PdfColor) -> Result<()> {
        let r = rect.clamp01();
        let (l, b, rr, t) = fr.map_rect(&r);
        let obj = PdfPagePathObject::new_rect(&self.doc, PdfRect::new_from_values(b, l, t, rr), None, None, Some(col))?;
        p.objects_mut().add_path_object(obj)?;
        Ok(())
    }

    /// 표시 좌표 기준 기준선 시작점 `at`에 글자 한 줄. angle은 반시계 방향 도.
    fn text_line(&mut self, p: &mut PdfPage<'static>, fr: &Frame, text: &str, at: (f32, f32), size: f32, bold: bool, col: PdfColor, angle: f32) -> Result<()> {
        let font = self.font(bold)?;
        let mut obj = PdfPageTextObject::new(&self.doc, text, font, PdfPoints::new(size))?;
        obj.set_fill_color(col)?;
        let th = angle.to_radians();
        let dir = (th.cos(), -th.sin());
        let up = (dir.1, -dir.0);
        let m = fr.matrix(at, (at.0 + dir.0, at.1 + dir.1), (at.0 + up.0, at.1 + up.1));
        obj.apply_matrix(m)?;
        p.objects_mut().add_text_object(obj)?;
        Ok(())
    }

    fn draw_watermark(&mut self, p: &mut PdfPage<'static>, fr: &Frame, w: &Watermark) -> Result<()> {
        let size = w.font_size_pt.clamp(6.0, 400.0);
        let tw = fonts::text_width(&w.text, size, true);
        let th = w.angle_deg.to_radians();
        let (cx, cy) = (fr.dw / 2.0, fr.dh / 2.0);
        let dir = (th.cos(), -th.sin());
        let up = (dir.1, -dir.0);
        // 글자 상자 중심이 쪽 중심에 오도록 시작점 보정(기준선 위로 size*0.35)
        let sx = cx - dir.0 * tw / 2.0 - up.0 * size * 0.35;
        let sy = cy - dir.1 * tw / 2.0 - up.1 * size * 0.35;
        self.text_line(p, fr, &w.text, (sx, sy), size, true, parse_color(&w.color, w.opacity), w.angle_deg)
    }

    fn draw_page_number(&mut self, p: &mut PdfPage<'static>, fr: &Frame, n: &PageNumbers, number: (i64, usize)) -> Result<()> {
        let label = n.format.replace("{n}", &number.0.to_string()).replace("{total}", &number.1.to_string());
        let size = n.font_size_pt.clamp(4.0, 72.0);
        let tw = fonts::text_width(&label, size, false);
        let margin = 28.0_f32.min(fr.dh * 0.06).max(12.0);
        let x = match n.position {
            NumPos::BottomCenter | NumPos::TopCenter => (fr.dw - tw) / 2.0,
            NumPos::BottomRight | NumPos::TopRight => fr.dw - tw - margin,
            NumPos::BottomLeft | NumPos::TopLeft => margin,
        };
        let y = match n.position {
            NumPos::BottomCenter | NumPos::BottomRight | NumPos::BottomLeft => fr.dh - margin * 0.7,
            _ => margin * 0.7 + size,
        };
        self.text_line(p, fr, &label, (x, y), size, false, parse_color(&n.color, 1.0), 0.0)
    }
}

/// 저장 대상 쪽에 새로 써 넣는 글자(입력한 글자·워터마크·쪽 번호)
fn used_chars(pages: &[&Page], opts: &ComposeOpts) -> BTreeSet<char> {
    let mut v: BTreeSet<char> = " 0123456789".chars().collect();
    for o in pages.iter().flat_map(|p| &p.overlays) {
        if let Overlay::Text { text, .. } = o {
            v.extend(text.chars());
        }
    }
    if let Some(w) = opts.watermark {
        v.extend(w.text.chars());
    }
    if let Some(n) = opts.page_numbers {
        v.extend(n.format.chars());
    }
    v.retain(|c| !c.is_control());
    v
}

/// 현재 쪽 목록에서 저장 대상 쪽(삭제 제외)을 골라 새 문서로 만든다.
pub fn compose_pages(sess: &Session, pages: &[&Page], opts: &ComposeOpts) -> Result<(PdfDocument<'static>, Vec<String>)> {
    let mut c = Composer::new(sess, pages, opts)?;
    let total = pages.len();
    let start = opts.page_numbers.map(|n| n.start_at).unwrap_or(1);
    for (i, p) in pages.iter().enumerate() {
        c.preload(&pages[i..], false)?;
        c.append(p, opts, (start + i as i64, total))?;
    }
    Ok((c.doc, c.warnings))
}
