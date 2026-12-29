//! 저장 공통. 원본은 덮어쓰지 않고 새 파일을 만든다.
use super::doc::{keep_password, session};
use modupdf_engine::types::SaveOptions;
use std::path::Path;

/// 앱 시작 때 한 번. qpdf 실행 파일은 앱의 네이티브 라이브러리 폴더에 있다.
pub fn init_engine(lib_dir: String, font_dir: String) {
    std::env::set_var("MODUPDF_FONT_DIR", font_dir);
    std::env::set_var("MODUPDF_QPDF", format!("{lib_dir}/libqpdf_exec.so"));
}

/// 엔진 기본 설정으로 저장(오버레이·가리기 반영, 가린 쪽은 안전하게 다시 만든다).
pub fn save_pdf(doc: u32, path: String) -> Result<(), String> {
    let mut opts: SaveOptions = serde_json::from_value(serde_json::json!({})).map_err(|e| e.to_string())?;
    keep_password(doc, &mut opts);
    session().save_document(doc, Path::new(&path), &opts, None, &|_, _| {}).map(|_| ()).map_err(|e| e.message)
}
