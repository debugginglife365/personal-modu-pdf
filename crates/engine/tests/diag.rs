//! 열기 실패 진단·앱 내부 복구·환경 점검 시험
mod common;
use modupdf_engine::diag;
use modupdf_engine::*;

fn pdf() -> Vec<u8> {
    diag::tiny_pdf()
}

#[test]
fn protected_file_is_reported_as_not_pdf_with_clues() {
    let mut b = b"<FASOO SECURE FILE>\x00\x01".to_vec();
    b.extend(std::iter::repeat(0xA7u8).take(6000));
    let mut s = Session::new();
    let e = s.open_bytes("secret.pdf", b, None).unwrap_err();
    assert_eq!(e.code, "NOT_PDF");
    assert!(e.message.contains("문서 보안"));
    let d = e.detail.unwrap();
    assert!(d.contains("FASOO") && d.contains("PDF 머리글(%PDF-): 없음"), "{d}");
}

#[test]
fn junk_before_and_after_still_opens() {
    let mut b = vec![0x1bu8; 3000]; // 1024바이트를 넘는 앞쪽 쓰레기(복합기 헤더 등)
    b.extend(pdf());
    b.extend(vec![0u8; 5000]);
    let mut s = Session::new();
    let st = s.open_bytes("scan.pdf", b, None).expect("앞뒤 쓰레기는 열려야 한다");
    assert_eq!(st.pages.len(), 1);
}

#[test]
fn truncated_file_failure_explains_each_step() {
    let b = pdf();
    // 쪽 객체 중간에서 잘린 파일
    let cut = b[..b.len() / 2].to_vec();
    let mut s = Session::new();
    match s.open_bytes("cut.pdf", cut, None) {
        Ok(_) => {} // 엔진이 복구해 열면 그것도 정상
        Err(e) => {
            assert!(e.code == "CORRUPT" || e.code == "QPDF_BLOCKED", "{}", e.code);
            let d = e.detail.expect("진단 내용이 있어야 한다");
            assert!(d.contains("PDF 엔진 오류"), "{d}");
            assert!(d.contains("끝 표시(%%EOF)"), "{d}");
        }
    }
}

#[test]
fn open_failures_carry_detail_in_open_documents() {
    let dir = std::env::temp_dir().join(format!("modupdf-diag-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("locked.pdf");
    std::fs::write(&p, b"NOTAPDF".repeat(500)).unwrap();
    let mut s = Session::new();
    let r = s.open_documents(&[p.clone()], &Default::default());
    assert_eq!(r.failed.len(), 1);
    assert_eq!(r.failed[0].code, "NOT_PDF");
    assert!(r.failed[0].detail.as_deref().unwrap_or("").contains("맨 앞 16바이트"));
    // 없는 파일은 OS 오류 코드까지
    let r2 = s.open_documents(&[dir.join("none.pdf")], &Default::default());
    assert_eq!(r2.failed[0].code, "FILE_NOT_FOUND");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn self_check_runs_and_main_items_pass() {
    let dir = std::env::temp_dir().join(format!("modupdf-check-dir-{}", std::process::id()));
    let items = diag::self_check(Some(&dir));
    let find = |n: &str| items.iter().find(|i| i.name.contains(n)).unwrap_or_else(|| panic!("없는 항목 {n}: {items:?}"));
    assert!(find("pdfium) 불러오기").ok);
    assert!(find("샘플 PDF").ok, "{:?}", find("샘플 PDF"));
    assert!(find("임시 폴더").ok);
    assert!(find("데이터 폴더").ok);
    let _ = std::fs::remove_dir_all(&dir);
}
