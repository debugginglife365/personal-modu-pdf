//! 보기·검색: PC판 엔진을 그대로 쓰는 연결부.
use modupdf_engine::{
    render::{self, Fmt, RenderOpts},
    text,
    types::{Page, Passwords, SaveOptions, TocItem},
    Session,
};
use std::{collections::HashMap, path::Path, sync::LazyLock, sync::Mutex, sync::MutexGuard};

static SESSION: LazyLock<Mutex<Session>> = LazyLock::new(|| Mutex::new(Session::new()));

/// 문서를 열 때 쓴 암호. 새 파일로 저장할 때도 같은 암호를 걸어 보호가 풀리지 않게 한다
static PASSWORDS: LazyLock<Mutex<HashMap<u32, String>>> = LazyLock::new(Default::default);

pub(crate) fn keep_password(doc: u32, options: &mut SaveOptions) {
    let Some(password) = PASSWORDS.lock().unwrap_or_else(|e| e.into_inner()).get(&doc).cloned() else { return };
    match &mut options.password {
        None => options.password = Some(Passwords { user: password.clone(), owner: password }),
        // 인쇄·복사 제한만 정한 경우에도 열기 암호는 남긴다
        Some(p) if p.user.is_empty() => p.user = password,
        Some(_) => {}
    }
}

pub(crate) fn session() -> MutexGuard<'static, Session> {
    SESSION.lock().unwrap_or_else(|e| e.into_inner())
}

pub struct PdfPageInfo {
    pub id: u64,
    pub width: f32,
    pub height: f32,
}

pub struct PdfInfo {
    pub id: u32,
    pub pages: Vec<PdfPageInfo>,
}

pub struct OpenReply {
    pub doc: Option<PdfInfo>,
    /// 암호가 필요하거나 틀림
    pub locked: bool,
    pub error: Option<String>,
}

pub struct HitBox {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

pub struct Hit {
    pub page: u32,
    pub before: String,
    pub found: String,
    pub after: String,
    pub boxes: Vec<HitBox>,
}

pub struct SearchReply {
    pub hits: Vec<Hit>,
    pub pages_without_text: u32,
}

pub struct Outline {
    pub title: String,
    pub page: Option<u32>,
    pub depth: u32,
}

const MAX_HITS: usize = 500;

pub fn open_pdf(path: String, password: Option<String>) -> OpenReply {
    match session().open_path(Path::new(&path), password.as_deref()) {
        Ok((d, _)) => {
            if d.encrypted {
                if let Some(p) = &password {
                    PASSWORDS.lock().unwrap_or_else(|e| e.into_inner()).insert(d.id, p.clone());
                }
            }
            OpenReply {
            doc: Some(PdfInfo {
                id: d.id,
                pages: d.pages.iter().map(|p| {
                    let (width, height) = render::display_size(p);
                    PdfPageInfo { id: p.id, width, height }
                }).collect(),
            }),
            locked: false,
            error: None,
            }
        }
        Err(e) => OpenReply { doc: None, locked: e.code.starts_with("PASSWORD_"), error: Some(e.message) },
    }
}

pub fn render_page(doc: u32, page_id: u64, width: u32) -> Result<Vec<u8>, String> {
    let opts = RenderOpts { width_px: Some(width.clamp(64, 3000)), scale: None, fmt: Fmt::Jpg, quality: 90, overlays: false };
    session().render_page(doc, page_id, &opts).map_err(|e| e.message)
}

pub fn close_pdf(doc: u32) {
    PASSWORDS.lock().unwrap_or_else(|e| e.into_inner()).remove(&doc);
    let _ = session().close_document(doc);
}

pub fn search_pdf(doc: u32, query: String) -> Result<SearchReply, String> {
    let s = session();
    let d = s.doc(doc).map_err(|e| e.message)?;
    let mut reply = SearchReply { hits: vec![], pages_without_text: 0 };
    for (index, page) in d.pages.iter().enumerate() {
        let Some(pc) = s.page_chars(page).map_err(|e| e.message)? else { continue };
        if !pc.has_text() {
            reply.pages_without_text += 1;
            continue;
        }
        for (start, end) in text::find_literal(&pc, &query, false) {
            if reply.hits.len() >= MAX_HITS {
                return Ok(reply);
            }
            reply.hits.push(hit(index as u32, page, &pc, start, end));
        }
    }
    Ok(reply)
}

fn hit(index: u32, page: &Page, pc: &text::PageChars, start: usize, end: usize) -> Hit {
    let cut = |a: usize, b: usize| -> String {
        pc.chars[a..b].iter().map(|c| if *c == '\n' { ' ' } else { *c }).collect()
    };
    Hit {
        page: index,
        before: cut(start.saturating_sub(12), start),
        found: cut(start, end),
        after: cut(end, (end + 30).min(pc.chars.len())),
        boxes: pc.rects_for(start, end).iter().map(|r| {
            let r = render::page_to_display(page, r);
            HitBox { x: r.x, y: r.y, w: r.w, h: r.h }
        }).collect(),
    }
}

pub fn outline(doc: u32) -> Result<Vec<Outline>, String> {
    let s = session();
    let ids: Vec<u64> = s.doc(doc).map_err(|e| e.message)?.pages.iter().map(|p| p.id).collect();
    let mut out = vec![];
    flatten(&s.get_toc(doc).map_err(|e| e.message)?, 0, &ids, &mut out);
    Ok(out)
}

fn flatten(items: &[TocItem], depth: u32, ids: &[u64], out: &mut Vec<Outline>) {
    for item in items {
        let page = item.page_id.and_then(|id| ids.iter().position(|p| *p == id)).map(|i| i as u32);
        out.push(Outline { title: item.title.clone(), page, depth });
        flatten(&item.children, depth + 1, ids, out);
    }
}

pub struct PageWord {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// 쪽의 낱말과 위치(화면 기준 0~1, 읽는 순서). 화면에서 글자를 골라 복사할 때 쓴다
pub fn page_words(doc: u32, page_id: u64) -> Result<Vec<PageWord>, String> {
    let s = session();
    let page = s.find_page(doc, page_id).map_err(|e| e.message)?;
    let Some(chars) = s.page_chars(page).map_err(|e| e.message)? else { return Ok(vec![]) };
    let mut out = vec![];
    let mut start = 0;
    for end in 0..=chars.chars.len() {
        if end < chars.chars.len() && !chars.chars[end].is_whitespace() {
            continue;
        }
        if end > start {
            if let Some(r) = chars.rects_for(start, end).into_iter().next() {
                let r = render::page_to_display(page, &r);
                out.push(PageWord { text: chars.chars[start..end].iter().collect(), x: r.x, y: r.y, w: r.w, h: r.h });
            }
        }
        start = end + 1;
    }
    Ok(out)
}
