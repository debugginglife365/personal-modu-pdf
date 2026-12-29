//! 쪽 정리·합치기·압축 연결부.
use super::doc::{keep_password, session, PdfPageInfo};
use modupdf_engine::{
    imagepdf::{write_image_pdf, ImgPage},
    render,
    types::SaveOptions,
    Session,
};
use std::path::Path;

fn pages_of(s: &Session, doc: u32) -> Result<Vec<PdfPageInfo>, String> {
    Ok(s.doc(doc).map_err(|e| e.message)?.pages.iter().filter(|p| !p.deleted).map(|p| {
        let (width, height) = render::display_size(p);
        PdfPageInfo { id: p.id, width, height }
    }).collect())
}

fn options(value: serde_json::Value) -> Result<SaveOptions, String> {
    serde_json::from_value(value).map_err(|e| e.to_string())
}

fn write(s: &Session, doc: u32, path: &str, opts: &SaveOptions, ids: Option<&[u64]>) -> Result<(), String> {
    let mut opts = opts.clone();
    keep_password(doc, &mut opts);
    s.save_document(doc, Path::new(path), &opts, ids, &|_, _| {}).map(|_| ()).map_err(|e| e.message)
}

pub fn rotate_pages(doc: u32, ids: Vec<u64>) -> Result<Vec<PdfPageInfo>, String> {
    let mut s = session();
    s.pages_rotate(doc, &ids, 90).map_err(|e| e.message)?;
    pages_of(&s, doc)
}

pub fn delete_pages(doc: u32, ids: Vec<u64>) -> Result<Vec<PdfPageInfo>, String> {
    let mut s = session();
    if pages_of(&s, doc)?.len() <= ids.len() {
        return Err("모든 쪽을 지울 수는 없습니다".into());
    }
    s.pages_set_deleted(doc, &ids, true).map_err(|e| e.message)?;
    pages_of(&s, doc)
}

/// [before] 앞으로 옮긴다. 없으면 맨 뒤.
pub fn move_pages(doc: u32, ids: Vec<u64>, before: Option<u64>) -> Result<Vec<PdfPageInfo>, String> {
    let mut s = session();
    s.pages_move(doc, &ids, before).map_err(|e| e.message)?;
    pages_of(&s, doc)
}

/// 고른 쪽만 새 파일로
pub fn save_selected(doc: u32, ids: Vec<u64>, path: String) -> Result<(), String> {
    write(&session(), doc, &path, &options(serde_json::json!({}))?, Some(&ids))
}

/// [dpi] 와 [quality] 로 그림을 줄여 저장. 그림으로 바꾸는 편이 더 커지면 엔진이 글자를 살려 저장한다.
pub fn compress_pdf(doc: u32, path: String, dpi: u32, quality: u8) -> Result<(), String> {
    let opts = options(serde_json::json!({"compress": {"imageDpi": dpi, "jpegQuality": quality}}))?;
    write(&session(), doc, &path, &opts, None)
}

/// PDF 와 사진(.jpg)을 받은 순서대로 하나의 PDF 로. 암호 문서는 합치지 않는다.
pub fn merge_files(paths: Vec<String>, path: String) -> Result<(), String> {
    let mut s = session();
    let mut docs = vec![];
    let result = (|| {
        for p in &paths {
            let name = p.rsplit('/').next().unwrap_or(p).to_string();
            let fail = |m: String| format!("{name}: {m}");
            let state = if p.to_lowercase().ends_with(".jpg") {
                let jpeg = std::fs::read(p).map_err(|e| fail(e.to_string()))?;
                let info = s.image_register(&jpeg).map_err(|e| fail(e.message))?;
                // 긴 변을 A4 긴 변(842pt)에 맞춘다
                let scale = 842.0 / info.w_px.max(info.h_px).max(1) as f32;
                let page = ImgPage {
                    w_px: info.w_px,
                    h_px: info.h_px,
                    w_pt: info.w_px as f32 * scale,
                    h_pt: info.h_px as f32 * scale,
                    gray: false,
                    words: vec![],
                    place: None,
                    jpeg,
                };
                s.open_bytes(&name, write_image_pdf(&[page]), None).map_err(|e| fail(e.message))?
            } else {
                s.open_path(Path::new(p), None).map_err(|e| fail(e.message))?.0
            };
            docs.push(state.id);
        }
        let merged = s.documents_merge(&docs, "합친 문서").map_err(|e| e.message)?;
        docs.push(merged.id);
        write(&s, merged.id, &path, &options(serde_json::json!({}))?, None)
    })();
    for id in docs {
        let _ = s.close_document(id);
    }
    result
}
