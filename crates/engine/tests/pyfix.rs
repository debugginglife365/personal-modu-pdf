//! 호환 열기(pypdf) 시험. 환경 변수를 바꾸므로 이 파일에는 시험을 하나만 둔다.
//! Python+pypdf 위치: MODUPDF_PYTHON(python 실행 파일)과 MODUPDF_PYREWRITE(pdf_rewrite.py)를 주거나,
//! 저장소의 resources/python(Windows 빌드에서 tools/fetch-deps.sh win 이 만든 것)을 쓴다. 둘 다 없으면 건너뛴다.
mod common;
use modupdf_engine::*;
use std::collections::HashMap;
use std::path::PathBuf;

fn locate() -> Option<(PathBuf, PathBuf)> {
    if let (Ok(p), Ok(s)) = (std::env::var("MODUPDF_PYTHON"), std::env::var("MODUPDF_PYREWRITE")) {
        return Some((p.into(), s.into()));
    }
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../resources/python");
    let py = root.join(if cfg!(windows) { "python.exe" } else { "python3" });
    let s = root.join("pdf_rewrite.py");
    (py.is_file() && s.is_file()).then_some((py, s))
}

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("modupdf-pyfix-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d.join(name)
}

#[test]
fn pypdf_fallback_opens_what_pdfium_and_qpdf_cannot() {
    // 빌드 때 준 판(MODUPDF_EDITION)이 그대로 반영되는지(같은 cargo 명령으로 돌리면 실행 때 값과 같다)
    assert_eq!(pyfix::lite_edition(), std::env::var("MODUPDF_EDITION").as_deref() == Ok("lite"));
    if pyfix::lite_edition() {
        let check = diag::self_check(None);
        assert!(check.iter().any(|i| i.name == "호환 열기(pypdf)" && i.ok && i.detail.contains("가벼운판")) || pyfix::available());
    }
    let Some((py, script)) = locate() else {
        eprintln!("Python+pypdf가 없어 호환 열기 시험을 건너뜁니다(MODUPDF_PYTHON·MODUPDF_PYREWRITE 또는 resources/python)");
        return;
    };
    // 트레일러의 /Root 이름이 깨진 파일: PDFium·qpdf는 문서 뿌리를 찾지 못하고, pypdf(strict=False)는 /Catalog를 찾아 연다
    let broken = String::from_utf8(diag::tiny_pdf()).unwrap().replace("/Root", "/Rooo").into_bytes();
    let f = tmp("scanner-like.pdf");
    std::fs::write(&f, &broken).unwrap();

    // 1) 호환 열기가 없으면 CORRUPT, 진단에 "찾지 못함"이 남는다
    std::env::set_var("MODUPDF_PYTHON", "/nonexistent/python");
    std::env::set_var("MODUPDF_PYREWRITE", "/nonexistent/pdf_rewrite.py");
    let mut s = Session::new();
    let e = s.open_path(&f, None).unwrap_err();
    assert_eq!(e.code, "CORRUPT", "{} {:?}", e.message, e.detail);
    let d = e.detail.unwrap_or_default();
    assert!(d.contains("호환 열기(pypdf)"), "{d}");

    // 2) 동봉 pypdf로 열린다 + 경고
    std::env::set_var("MODUPDF_PYTHON", &py);
    std::env::set_var("MODUPDF_PYREWRITE", &script);
    assert!(pyfix::version().unwrap().starts_with("pypdf "));
    let mut s = Session::new();
    let r = s.open_documents(&[f.clone()], &HashMap::new());
    assert!(r.failed.is_empty(), "{:?}", r.failed.iter().map(|f| (&f.code, &f.detail)).collect::<Vec<_>>());
    assert_eq!(r.opened.len(), 1);
    assert_eq!(r.opened[0].pages.len(), 1);
    assert!(s.last_open_pypdf);
    assert!(r.warnings.iter().any(|w| w.message.contains("호환 열기(pypdf)")));

    // 3) 정상 PDF는 호환 열기를 거치지 않는다
    let ok = tmp("ok.pdf");
    std::fs::write(&ok, diag::tiny_pdf()).unwrap();
    let mut s = Session::new();
    s.open_path(&ok, None).unwrap();
    assert!(!s.last_open_pypdf);

    // 4) pypdf도 못 읽는 파일: 이유가 진단에 들어간다
    let junk = tmp("junk.pdf");
    std::fs::write(&junk, b"%PDF-1.4\n garbage garbage garbage\n%%EOF").unwrap();
    let mut s = Session::new();
    let e = s.open_path(&junk, None).unwrap_err();
    assert_eq!(e.code, "CORRUPT");
    assert!(e.detail.unwrap_or_default().contains("호환 열기(pypdf) 실패"));
}
