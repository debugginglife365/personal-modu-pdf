//! 글자 인식 결과를 문서에 넣는 연결부. 저장하면 보이지 않는 글자 층이 되어 검색·복사가 된다.
use super::doc::session;
use modupdf_engine::{
    ocr::{OcrPageResult, OcrResult},
    types::{Rect, Word},
};

pub struct OcrLine {
    pub text: String,
    /// 화면에 보이는 쪽 기준 0~1
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

pub struct OcrPage {
    pub page_id: u64,
    pub lines: Vec<OcrLine>,
}

/// 글자가 없어 인식이 필요한 쪽
pub fn pages_without_text(doc: u32) -> Result<Vec<u64>, String> {
    Ok(session().scan_text_layers(doc).map_err(|e| e.message)?.into_iter().filter(|(_, has)| !has).map(|(id, _)| id).collect())
}

pub fn apply_ocr(doc: u32, pages: Vec<OcrPage>) -> Result<u32, String> {
    let mut s = session();
    let result_id = format!("phone-{doc}");
    let pages = pages.into_iter().map(|p| OcrPageResult {
        page_id: p.page_id,
        text: String::new(),
        words: Some(p.lines.into_iter().map(|l| Word { t: l.text, rect: Rect::new(l.x, l.y, l.w, l.h) }).collect()),
    }).collect();
    s.ocr_results.insert(result_id.clone(), OcrResult { result_id: result_id.clone(), engine: "phone".into(), pages, failures: vec![] });
    let applied = s.ocr_apply(&result_id, doc).map_err(|e| e.message);
    s.ocr_results.remove(&result_id);
    applied.map(|a| a.applied as u32)
}
