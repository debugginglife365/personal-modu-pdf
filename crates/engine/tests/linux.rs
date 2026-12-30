//! Linux에서 Windows 전용 기능을 대신하는 것들의 실제 실행 시험. 도구(tesseract·soffice·키링)가 필요해
//! `MODUPDF_TEST_LINUX=1`인 시험 환경(tools/linux-builder.Dockerfile)에서만 돈다.
#![cfg(target_os = "linux")]
mod common;
use common::*;
use modupdf_engine::ocr::*;
use modupdf_engine::testutil::*;
use modupdf_engine::*;

fn enabled() -> bool {
    std::env::var_os("MODUPDF_TEST_LINUX").is_some()
}

#[test]
fn builtin_ocr_reads_korean_and_applies_to_document() {
    if !enabled() {
        return;
    }
    let mut s = Session::new();
    let d = open(&mut s, "scan.pdf", scan_pdf(&[vec!["대한민국 서울특별시", "Invoice Number 2026"]]));
    let st = engine_status(&CodexCli::new());
    assert!(st.iter().any(|e| e.engine == "windows" && e.available), "{st:?}");
    let plan = s.ocr_plan(d.id, None, OcrEngineConfig::Windows { lang: Some("ko".into()) }, None).unwrap();
    assert!(!plan.external);
    let r = s.ocr_run(&plan.plan_id, false, &|_, _| {}).unwrap();
    let text = s.ocr_text(&r.result_id).unwrap();
    assert!(text.contains("Invoice") && text.contains("2026"), "{text}");
    assert!(text.chars().any(|c| ('가'..='힣').contains(&c)), "{text}");
    assert_eq!(s.ocr_apply(&r.result_id, d.id).unwrap().applied, 1);
    assert!(!s.search_text(d.id, "Invoice", false).unwrap().hits.is_empty());
}

#[test]
fn libreoffice_and_pptx_conversions() {
    if !enabled() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let pdf = write_tmp(dir.path(), "한글 문서.pdf", &text_pdf(&[vec!["Linux 변환 시험 문서"], vec!["second page"]]));
    let docx = dir.path().join("결과.docx");
    office::pdf_to_docx(&pdf, &docx).unwrap();
    assert!(std::fs::read(&docx).unwrap().starts_with(b"PK"));
    let back = dir.path().join("다시.pdf");
    office::to_pdf(&docx, &back).unwrap();
    assert!(std::fs::read(&back).unwrap().starts_with(b"%PDF"));

    let mut s = Session::new();
    let d = open(&mut s, "a.pdf", std::fs::read(&pdf).unwrap());
    let img = dir.path().join("img");
    std::fs::create_dir_all(&img).unwrap();
    let (files, sizes) = s.page_images(d.id, &img).unwrap();
    let pptx = dir.path().join("슬라이드.pptx");
    office::images_to_pptx(&files, sizes[0], &sizes, &pptx).unwrap();
    // LibreOffice가 직접 만든 pptx를 열어 두 쪽짜리 PDF로 바꿀 수 있어야 한다
    let out = dir.path().join("슬라이드.pdf");
    office::to_pdf(&pptx, &out).unwrap();
    let p = open(&mut s, "p.pdf", std::fs::read(&out).unwrap());
    assert_eq!(p.pages.len(), 2);
    assert!(std::fs::read_dir(qpdf::temp_dir()).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().contains("office")), "작업 폴더가 남음");
}

#[test]
fn temp_dir_is_private() {
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(std::fs::metadata(qpdf::temp_dir()).unwrap().permissions().mode() & 0o777, 0o700);
}

#[test]
fn pages_paste_across_windows() {
    if !enabled() {
        return;
    }
    let mut a = Session::new();
    let da = open(&mut a, "a.pdf", text_pdf(&[vec!["하나"], vec!["둘"]]));
    let r = a.pages_copy(da.id, &[da.pages[1].id], Some(0)).unwrap();
    assert!(r.shared);
    let clipboard = clip::take_outbox().unwrap();
    // 다른 창(다른 세션)
    let mut b = Session::new();
    let db = open(&mut b, "b.pdf", text_pdf(&[vec!["받는 문서"]]));
    clip::set_inbox(Some(clipboard.clone()));
    let (st, ids) = b.pages_paste(db.id, None, Some(0)).unwrap();
    assert_eq!((st.pages.len(), ids.len()), (2, 1));
    // 다른 것을 복사해 전용 형식이 사라지면, 복사했던 창에서도 옛 쪽을 붙이지 않는다
    clip::set_inbox(None);
    assert_eq!(a.pages_paste(da.id, None, Some(0)).unwrap_err().code, "CLIPBOARD_EMPTY");
    assert_eq!(b.pages_paste(db.id, None, Some(0)).unwrap_err().code, "CLIPBOARD_EMPTY");
    // 복사한 그대로면 같은 창에서는 쪽을 그대로 복제한다
    clip::set_inbox(Some(clipboard));
    assert_eq!(a.pages_paste(da.id, None, Some(0)).unwrap().0.pages.len(), 3);
}

#[test]
fn signature_vault_uses_login_keyring() {
    if !enabled() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let v = vault::Vault::new(dir.path().to_path_buf(), vault::default_store());
    assert!(v.is_protected());
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(20, 10, image::Rgba([0, 0, 0, 255])).write_to(&mut png, image::ImageFormat::Png).unwrap();
    let item = v.add("내 서명", "signature", png.get_ref()).unwrap();
    assert_eq!(v.list().len(), 1);
    assert!(v.png(&item.id).unwrap().starts_with(b"\x89PNG"));
    let raw = std::fs::read(dir.path().join(format!("{}.sig", item.id))).unwrap();
    assert!(!raw.windows(8).any(|w| w == b"\"png_b64"), "평문이 저장됨");
    v.delete(&item.id).unwrap();
}
