//! 글자 추출·검색·목차·단어 상자, 저장 결과의 글자 재추출 검사.
use crate::error::{Error, Result};
use crate::rt::pdfium;
use crate::session::Session;
use crate::types::*;
use pdfium_render::prelude::*;

/// 쪽의 글자 목록. rect는 기본 쪽 정규화 좌표(없으면 줄바꿈 등 위치 없는 글자).
pub struct PageChars {
    pub chars: Vec<char>,
    pub rects: Vec<Option<Rect>>,
}

impl PageChars {
    pub fn has_text(&self) -> bool {
        self.chars.iter().zip(&self.rects).any(|(c, r)| !c.is_whitespace() && r.is_some())
    }
    pub fn string(&self) -> String {
        self.chars.iter().collect()
    }
    /// [start,end) 글자 구간의 상자들. 같은 줄은 하나로 합친다.
    pub fn rects_for(&self, start: usize, end: usize) -> Vec<Rect> {
        let mut out: Vec<Rect> = vec![];
        for i in start..end.min(self.chars.len()) {
            let Some(r) = self.rects[i] else { continue };
            if self.chars[i].is_whitespace() && r.w <= 0.0 {
                continue;
            }
            match out.last_mut() {
                Some(l) if same_line(l, &r) => *l = l.union(&r),
                _ => out.push(r),
            }
        }
        out
    }
}

/// OCR 단어 -> 글자별 상자(단어 상자를 글자 수로 가로 균등 분할). 줄이 바뀌면 줄바꿈 글자를 넣는다.
fn chars_from_words(words: &[Word]) -> PageChars {
    let (mut chars, mut rects) = (vec![], vec![]);
    let mut prev: Option<Rect> = None;
    for w in words {
        let n = w.t.chars().count();
        if n == 0 {
            continue;
        }
        if let Some(p) = &prev {
            chars.push(if same_line(p, &w.rect) { ' ' } else { '\n' });
            rects.push(None);
        }
        for (i, ch) in w.t.chars().enumerate() {
            chars.push(ch);
            rects.push(Some(Rect { x: w.rect.x + w.rect.w * i as f32 / n as f32, y: w.rect.y, w: w.rect.w / n as f32, h: w.rect.h }));
        }
        prev = Some(w.rect);
    }
    PageChars { chars, rects }
}

fn same_line(a: &Rect, b: &Rect) -> bool {
    let (ca, cb) = (a.center().1, b.center().1);
    let h = a.h.min(b.h).max(1e-6);
    (ca - cb).abs() < h * 0.6 && b.x >= a.x - 0.02 && b.x <= a.right() + 0.1
}

/// 사용자 공간(고유 회전 전) 사각형 → 기본 쪽(고유 회전 적용) 정규화 좌표
pub(crate) fn norm(r: &PdfRect, geom: &Geom) -> Rect {
    let a1 = (r.left().value - geom.x0) / geom.uw;
    let a2 = (r.right().value - geom.x0) / geom.uw;
    let b1 = 1.0 - (r.top().value - geom.y0) / geom.uh;
    let b2 = 1.0 - (r.bottom().value - geom.y0) / geom.uh;
    let map = |a: f32, b: f32| match geom.r0 {
        90 => (1.0 - b, a),
        180 => (1.0 - a, 1.0 - b),
        270 => (b, 1.0 - a),
        _ => (a, b),
    };
    let (u1, v1) = map(a1, b1);
    let (u2, v2) = map(a2, b2);
    Rect { x: u1.min(u2), y: v1.min(v2), w: (u1 - u2).abs(), h: (v1 - v2).abs() }
}

pub(crate) struct Geom {
    x0: f32,
    y0: f32,
    uw: f32,
    uh: f32,
    r0: u16,
}

pub(crate) fn geom_of(pg: &PdfPage) -> Geom {
    let r0 = crate::compose::rot_to_deg(pg.rotation().unwrap_or(PdfPageRenderRotation::None));
    let (dw, dh) = (pg.width().value, pg.height().value);
    let (uw, uh) = if r0 % 180 == 90 { (dh, dw) } else { (dw, dh) };
    let (x0, y0) = pg.boundaries().bounding().map(|b| (b.bounds.left().value, b.bounds.bottom().value)).unwrap_or((0.0, 0.0));
    Geom { x0, y0, uw, uh, r0 }
}

pub fn chars_of_page(pg: &PdfPage) -> Result<PageChars> {
    let text = pg.text()?;
    let geom = geom_of(pg);
    let mut chars = vec![];
    let mut rects = vec![];
    for c in text.chars().iter() {
        let u = c.unicode_char().unwrap_or('\u{FFFD}');
        if (u as u32) < 0x20 || u == '\u{FFFE}' {
            chars.push('\n');
            rects.push(None);
            continue;
        }
        let u = if u.is_whitespace() { ' ' } else { u }; // NBSP·전각 공백 등을 일반 공백으로
        chars.push(u);
        let r = c.loose_bounds().ok().filter(|b| b.width().value > 0.0 || b.height().value > 0.0).map(|b| norm(&b, &geom));
        rects.push(r.map(|r| r.clamp01()));
    }
    Ok(PageChars { chars, rects })
}

impl Session {
    /// 쪽의 글자·상자. 빈 쪽은 None.
    /// 문서에 적용한 OCR 단어가 있고 원본 쪽에 글자 층이 없으면 그 단어를 글자로 쓴다
    pub fn page_chars(&self, page: &Page) -> Result<Option<PageChars>> {
        let base = self.base_chars(page)?;
        if let Some(w) = &page.ocr {
            if base.as_ref().map_or(true, |b| !b.has_text()) {
                return Ok(Some(chars_from_words(w)));
            }
        }
        Ok(base)
    }

    /// 원본 쪽(PDFium)에 있는 글자
    pub fn base_chars(&self, page: &Page) -> Result<Option<PageChars>> {
        match page.src {
            PageSrc::Blank { .. } => Ok(None),
            PageSrc::Source { source, page: pi } => {
                let src = self.sources.get(&source).ok_or_else(|| Error::internal("원본 파일이 닫혔습니다"))?;
                let pg = src.doc.pages().get(pi as i32)?;
                Ok(Some(chars_of_page(&pg)?))
            }
        }
    }

    pub fn page_text(&self, doc: u32, page_id: u64) -> Result<PageText> {
        let page = self.find_page(doc, page_id)?;
        let Some(pc) = self.page_chars(page)? else {
            return Ok(PageText { has_text_layer: false, text: String::new(), words: vec![] });
        };
        let mut words = vec![];
        let mut i = 0;
        let n = pc.chars.len();
        while i < n {
            if pc.chars[i].is_whitespace() || pc.rects[i].is_none() {
                i += 1;
                continue;
            }
            let start = i;
            while i < n && !pc.chars[i].is_whitespace() && pc.rects[i].is_some() {
                i += 1;
            }
            // 한 단어가 줄을 넘지 않도록 같은 줄로 나눠 담는다
            for r in pc.rects_for(start, i) {
                let t: String = pc.chars[start..i].iter().collect();
                words.push(Word { t, rect: r });
            }
        }
        Ok(PageText { has_text_layer: pc.has_text(), text: pc.string(), words })
    }

    pub fn scan_text_layers(&self, doc: u32) -> Result<Vec<(u64, bool)>> {
        let d = self.doc(doc)?;
        let mut v = vec![];
        for p in d.pages.iter() {
            let has = self.page_chars(p)?.map(|c| c.has_text()).unwrap_or(false);
            v.push((p.id, has));
        }
        Ok(v)
    }

    pub fn search_text(&self, doc: u32, query: &str, case_sensitive: bool) -> Result<SearchResult> {
        if query.is_empty() {
            return Err(Error::invalid("검색어를 입력하세요"));
        }
        let d = self.doc(doc)?;
        let mut res = SearchResult { hits: vec![], pages_without_text: vec![] };
        for p in d.pages.iter().filter(|p| !p.deleted) {
            let Some(pc) = self.page_chars(p)? else { continue };
            if !pc.has_text() {
                res.pages_without_text.push(p.id);
                continue;
            }
            let spans = find_literal(&pc, query, case_sensitive);
            let rects: Vec<Rect> = spans.iter().flat_map(|(s, e)| pc.rects_for(*s, *e)).collect();
            if !rects.is_empty() {
                res.hits.push(SearchHit { page_id: p.id, rects });
            }
        }
        Ok(res)
    }

    pub fn get_toc(&self, doc: u32) -> Result<Vec<TocItem>> {
        let d = self.doc(doc)?;
        let mut sources: Vec<u32> = vec![];
        for p in &d.pages {
            if let PageSrc::Source { source, .. } = p.src {
                if !sources.contains(&source) {
                    sources.push(source);
                }
            }
        }
        let mut groups: Vec<(String, Vec<TocItem>)> = vec![];
        for sid in sources {
            let Some(src) = self.sources.get(&sid) else { continue };
            let find = |idx: i32| -> Option<u64> {
                d.pages.iter().find(|p| matches!(p.src, PageSrc::Source { source, page } if source == sid && page as i32 == idx) && !p.deleted).map(|p| p.id)
            };
            let items = match src.doc.bookmarks().root() {
                Some(root) => walk_bookmarks(Some(root), &find),
                None => match src.doc.bookmarks().iter().next() {
                    Some(first) => walk_bookmarks(Some(first), &find),
                    None => vec![],
                },
            };
            groups.push((src.name.clone(), items));
        }
        if groups.len() == 1 {
            Ok(groups.pop().unwrap().1)
        } else {
            Ok(groups.into_iter().filter(|(_, v)| !v.is_empty()).map(|(n, v)| TocItem { title: n, page_id: None, children: v }).collect())
        }
    }
}

fn walk_bookmarks(first: Option<PdfBookmark<'_>>, find: &dyn Fn(i32) -> Option<u64>) -> Vec<TocItem> {
    let mut out = vec![];
    let mut cur = first;
    let mut guard = 0;
    while let Some(b) = cur {
        guard += 1;
        if guard > 5000 {
            break;
        }
        let title = b.title().unwrap_or_default();
        let page_idx = b.destination().and_then(|d| d.page_index().ok()).map(|i| i as i32);
        let children = walk_bookmarks(b.first_child(), find);
        out.push(TocItem { title, page_id: page_idx.and_then(|i| find(i)), children });
        cur = b.next_sibling();
    }
    out
}

pub fn find_literal(pc: &PageChars, q: &str, case_sensitive: bool) -> Vec<(usize, usize)> {
    let norm_c = |c: char| if case_sensitive { c } else { c.to_lowercase().next().unwrap_or(c) };
    let qs: Vec<char> = q.chars().filter(|c| !c.is_whitespace()).map(norm_c).collect();
    if qs.is_empty() {
        return vec![];
    }
    // 공백을 무시하고 맞춘다(글자 사이 공백·줄바꿈 때문에 놓치지 않기 위해)
    let idx: Vec<usize> = (0..pc.chars.len()).filter(|i| !pc.chars[*i].is_whitespace()).collect();
    let hay: Vec<char> = idx.iter().map(|i| norm_c(pc.chars[*i])).collect();
    let mut out = vec![];
    let mut i = 0;
    while i + qs.len() <= hay.len() {
        if hay[i..i + qs.len()] == qs[..] {
            out.push((idx[i], idx[i + qs.len() - 1] + 1));
            i += qs.len();
        } else {
            i += 1;
        }
    }
    out
}

/// 저장된 PDF에서 글자를 다시 뽑아 남은 글자를 센다. `secrets`가 남아 있으면 따로 센다.
pub fn verify_pdf_bytes(bytes: Vec<u8>, password: Option<&str>, secrets: &[String]) -> Result<VerifyReport> {
    let doc = pdfium()?.load_pdf_from_byte_vec(bytes, password)?;
    let mut rep = VerifyReport::default();
    let norm_secrets: Vec<Vec<char>> = secrets.iter().map(|s| s.chars().filter(|c| !c.is_whitespace()).collect()).filter(|v: &Vec<char>| !v.is_empty()).collect();
    for i in 0..doc.pages().len() {
        let pg = doc.pages().get(i)?;
        let pc = chars_of_page(&pg)?;
        let nonws: Vec<char> = pc.chars.iter().copied().filter(|c| !c.is_whitespace()).collect();
        rep.chars_found += nonws.len();
        for s in &norm_secrets {
            if nonws.len() >= s.len() {
                rep.secrets_found += nonws.windows(s.len()).filter(|w| *w == &s[..]).count();
            }
        }
        rep.pages_checked += 1;
    }
    rep.ok = rep.chars_found == 0 && rep.secrets_found == 0;
    Ok(rep)
}

pub fn verify_pdf_file(path: &std::path::Path, password: Option<&str>) -> Result<VerifyReport> {
    verify_pdf_bytes(std::fs::read(path)?, password, &[])
}
