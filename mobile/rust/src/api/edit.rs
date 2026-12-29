//! 서명·글자·마스킹·보안 연결부.

use super::doc::{keep_password, session};
use modupdf_engine::{render, types::{Align, ImageKind, MaskOrigin, Overlay, SaveMode, SaveOptions, TextKind}};

#[derive(Clone)]
pub struct EditRect { pub x: f32, pub y: f32, pub w: f32, pub h: f32 }

pub struct MaskCandidate {
    pub id: u64,
    pub page: u32,
    pub kind: String,
    pub preview: String,
    pub rects: Vec<EditRect>,
}

pub struct FindReply { pub candidates: Vec<MaskCandidate>, pub pages_without_text: u32 }
pub struct ImageReply { pub image_id: u32, pub width: u32, pub height: u32, pub png: Vec<u8> }
pub struct VerifyReply { pub ok: bool, pub chars_found: u32, pub pages_checked: u32 }

fn page_index(s: &modupdf_engine::Session, doc: u32, page: u64) -> Result<usize, String> {
    s.doc(doc).map_err(|e| e.message)?.pages.iter().position(|p| p.id == page).ok_or_else(|| "쪽을 찾을 수 없습니다".into())
}

fn page_rect(s: &modupdf_engine::Session, doc: u32, page: u64, r: EditRect) -> Result<modupdf_engine::types::Rect, String> {
    let p = &s.doc(doc).map_err(|e| e.message)?.pages[page_index(s, doc, page)?];
    Ok(render::display_to_page(p, &modupdf_engine::types::Rect { x: r.x, y: r.y, w: r.w, h: r.h }))
}

fn display_rect(s: &modupdf_engine::Session, doc: u32, page: u64, r: modupdf_engine::types::Rect) -> Result<EditRect, String> {
    let p = &s.doc(doc).map_err(|e| e.message)?.pages[page_index(s, doc, page)?];
    let r = render::page_to_display(p, &r);
    Ok(EditRect { x: r.x, y: r.y, w: r.w, h: r.h })
}

pub fn add_text(doc: u32, page: u64, rect: EditRect, text: String, font_size: f32, bold: bool) -> Result<u64, String> {
    let mut s = session();
    let r = page_rect(&s, doc, page, rect)?;
    s.overlay_add(doc, page, Overlay::Text { id: 0, rect: r, text, font_size_pt: font_size, color: "#000000".into(), bold, align: Align::Left, kind: TextKind::Text }).map(|o| o.id()).map_err(|e| e.message)
}

pub fn add_check(doc: u32, page: u64, rect: EditRect) -> Result<u64, String> {
    let mut s = session();
    let r = page_rect(&s, doc, page, rect)?;
    s.overlay_add(doc, page, Overlay::Check { id: 0, rect: r, color: "#000000".into() }).map(|o| o.id()).map_err(|e| e.message)
}

pub fn add_mask(doc: u32, page: u64, rect: EditRect) -> Result<u64, String> {
    let mut s = session();
    let r = page_rect(&s, doc, page, rect)?;
    s.overlay_add(doc, page, Overlay::Mask { id: 0, rect: r, color: "#000000".into(), origin: MaskOrigin::Manual }).map(|o| o.id()).map_err(|e| e.message)
}

pub fn register_image(_doc: u32, bytes: Vec<u8>) -> Result<ImageReply, String> {
    let mut s = session();
    let raw = s.image_register(&bytes).map_err(|e| e.message)?;
    // 흰 종이 배경은 투명하게, 둘레 여백은 잘라낸다
    let i = s.image_prepare(raw.image_id, true, 235, true).map_err(|e| e.message)?;
    // 미리보기도 저장에 쓰는 그림(배경을 지운 것)을 그대로 보여 준다
    let rgba = s.image_rgba(i.image_id).map_err(|e| e.message)?;
    let png = render::encode(&image::DynamicImage::ImageRgba8(rgba), render::Fmt::Png, 100).map_err(|e| e.message)?;
    Ok(ImageReply { image_id: i.image_id, width: i.w_px, height: i.h_px, png })
}

pub fn add_image(doc: u32, page: u64, rect: EditRect, image_id: u32, kind: String) -> Result<u64, String> {
    let mut s = session();
    let r = page_rect(&s, doc, page, rect)?;
    let kind = match kind.as_str() { "stamp" => ImageKind::Stamp, _ => ImageKind::Signature };
    s.overlay_add(doc, page, Overlay::Image { id: 0, rect: r, image_id, opacity: 1.0, kind }).map(|o| o.id()).map_err(|e| e.message)
}

pub fn update_overlay(doc: u32, page: u64, overlay_id: u64, rect: EditRect) -> Result<(), String> {
    let mut s = session();
    let r = page_rect(&s, doc, page, rect)?;
    let mut o = s.doc(doc).map_err(|e| e.message)?.pages.iter().find(|p| p.id == page).and_then(|p| p.overlays.iter().find(|o| o.id() == overlay_id)).cloned().ok_or_else(|| "편집 항목을 찾을 수 없습니다".to_string())?;
    o.set_rect(r);
    s.overlay_update(doc, page, o).map(|_| ()).map_err(|e| e.message)
}

pub fn remove_overlay(doc: u32, page: u64, overlay_id: u64) -> Result<(), String> {
    session().overlay_remove(doc, page, overlay_id).map_err(|e| e.message)
}

fn find_reply(s: &modupdf_engine::Session, doc: u32, r: modupdf_engine::types::FindResult) -> Result<FindReply, String> {
    let mut out = vec![];
    for c in r.candidates {
        let page = page_index(s, doc, c.page_id)? as u32;
        out.push(MaskCandidate { id: c.id, page, kind: c.kind, preview: c.preview, rects: c.rects.into_iter().map(|r| display_rect(s, doc, c.page_id, r)).collect::<Result<_, _>>()? });
    }
    Ok(FindReply { candidates: out, pages_without_text: r.pages_without_text.len() as u32 })
}

pub fn find_pii(doc: u32, kinds: Vec<String>) -> Result<FindReply, String> {
    let mut s = session();
    let found = s.mask_find_pii(doc, &kinds, None).map_err(|e| e.message)?;
    find_reply(&s, doc, found)
}

pub fn find_words(doc: u32, words: Vec<String>) -> Result<FindReply, String> {
    let mut s = session();
    let found = s.mask_find_words(doc, &words, false).map_err(|e| e.message)?;
    find_reply(&s, doc, found)
}

pub fn apply_masks(doc: u32, candidate_ids: Vec<u32>) -> Result<(), String> {
    let ids: Vec<u64> = candidate_ids.into_iter().map(u64::from).collect();
    session().mask_apply(doc, &ids, None).map(|_| ()).map_err(|e| e.message)
}

pub fn save_edit(doc: u32, path: String, password: Option<String>, strip_hidden: bool, safe: bool, decrypt: bool) -> Result<VerifyReply, String> {
    let mut o = SaveOptions::default();
    o.strip_hidden = strip_hidden;
    o.strip_annotations = strip_hidden;
    o.mode = if safe { SaveMode::SafeImage } else { SaveMode::Auto };
    o.password = password.map(|p| modupdf_engine::types::Passwords { user: p.clone(), owner: p });
    if !decrypt {
        keep_password(doc, &mut o);
    }
    let r = session().save_document(doc, std::path::Path::new(&path), &o, None, &|_, _| {}).map_err(|e| e.message)?;
    let v = r.verify.unwrap_or_default();
    Ok(VerifyReply { ok: v.ok, chars_found: v.chars_found as u32, pages_checked: v.pages_checked as u32 })
}

pub fn add_highlight(doc: u32, page: u64, rect: EditRect) -> Result<u64, String> {
    let mut s = session();
    let r = page_rect(&s, doc, page, rect)?;
    s.overlay_add(doc, page, Overlay::Highlight { id: 0, rect: r, color: "#ffe600".into(), opacity: 0.4 }).map(|o| o.id()).map_err(|e| e.message)
}

/// 넣어 둔 글자의 내용을 바꾼다
pub fn set_text(doc: u32, page: u64, overlay_id: u64, text: String) -> Result<(), String> {
    let mut s = session();
    let mut o = s.doc(doc).map_err(|e| e.message)?.pages.iter().find(|p| p.id == page).and_then(|p| p.overlays.iter().find(|o| o.id() == overlay_id)).cloned().ok_or_else(|| "편집 항목을 찾을 수 없습니다".to_string())?;
    if let Overlay::Text { text: t, .. } = &mut o {
        *t = text;
    }
    s.overlay_update(doc, page, o).map(|_| ()).map_err(|e| e.message)
}
