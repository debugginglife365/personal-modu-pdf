//! 글자 인식 결과를 문서에 넣는 연결부. 저장하면 보이지 않는 글자 층이 되어 검색·복사가 된다.
use super::doc::session;
use modupdf_engine::{
    ocr::{OcrPageResult, OcrResult},
    types::{Passwords, Rect, SaveOptions, Word},
};
use std::path::Path;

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

/// 인식한 글자 층을 [path] 의 앱 안 복사본에 그대로 넣는다. 암호 문서는 같은 암호를 유지한다.
/// 받은 곳(카톡·메일·파일 앱)의 원본은 건드리지 않는다.
pub fn write_ocr_into(doc: u32, path: String, password: Option<String>) -> Result<(), String> {
    let mut opts: SaveOptions = serde_json::from_value(serde_json::json!({})).map_err(|e| e.to_string())?;
    opts.password = password.map(|p| Passwords { user: p.clone(), owner: p });
    let temp = format!("{path}.ocr.part");
    session()
        .save_document(doc, Path::new(&temp), &opts, None, &|_, _| {})
        .map_err(|e| e.message)?;
    let pages = session().doc(doc).map_err(|e| e.message)?.pages.iter().filter(|p| !p.deleted).count();
    let mut check = modupdf_engine::Session::new();
    let opened = check.open_bytes("check", std::fs::read(&temp).map_err(|e| e.to_string())?, opts.password.as_ref().map(|p| p.user.as_str()));
    if opened.map(|d| d.pages.len()).ok() != Some(pages) {
        let _ = std::fs::remove_file(&temp);
        return Err("적용한 결과를 확인하지 못해 원래 문서를 그대로 두었습니다".into());
    }
    std::fs::rename(&temp, &path).map_err(|e| {
        let _ = std::fs::remove_file(&temp);
        e.to_string()
    })
}
