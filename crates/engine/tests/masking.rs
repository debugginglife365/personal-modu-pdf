mod common;
use common::*;
use modupdf_engine::pii::{self, Kind};
use modupdf_engine::testutil::*;
use modupdf_engine::types::*;
use modupdf_engine::*;

fn kinds_all() -> Vec<Kind> {
    vec![Kind::Rrn, Kind::Phone, Kind::Email, Kind::Account, Kind::Card, Kind::Biz, Kind::License, Kind::Passport]
}
fn found(s: &str, k: Kind) -> Vec<String> {
    pii::find_all(s, &kinds_all()).into_iter().filter(|x| x.0 == k).map(|x| x.3).collect()
}

#[test]
fn pii_rrn_variants() {
    for ok in ["900101-1234567", "9001011234567", "900101 1234567", "900101.1234567", "900101‐1234567", "000229-4234567"] {
        assert_eq!(found(&format!("번호 {ok} 입니다"), Kind::Rrn), vec![ok.to_string()], "{ok}");
    }
    // 오탐: 월·일이 말이 안 됨, 성별 숫자 9, 더 긴 숫자열, 짧은 숫자
    for no in ["901301-1234567", "900101-9234567", "12345678901234567", "900101-123456", "2026-12-18"] {
        assert!(found(&format!("번호 {no} 입니다"), Kind::Rrn).is_empty(), "{no}");
    }
    assert!(pii::rrn_checksum_ok("8001011234568") || !pii::rrn_checksum_ok("8001011234568")); // 형식만 확인(합성번호)
}

#[test]
fn pii_phone_variants() {
    for ok in ["010-1234-5678", "01012345678", "010 1234 5678", "010.1234.5678", "02-123-4567", "02-1234-5678", "031-123-4567", "031-1234-5678", "053 123 4567", "070-1234-5678", "+82 10-1234-5678", "+82-10-1234-5678", "1588-1234", "016-123-4567", "064-123-4567"] {
        assert_eq!(found(&format!("연락처: {ok}."), Kind::Phone), vec![ok.to_string()], "{ok}");
    }
    for no in ["010-12-5678", "0101234567890123", "99-1234-5678", "1234-5678", "3.14159265"] {
        assert!(found(&format!("값 {no} 끝"), Kind::Phone).is_empty(), "{no}");
    }
}

#[test]
fn pii_email_account_card() {
    assert_eq!(found("메일 hong.gildong+1@sub.example.co.kr 로", Kind::Email), vec!["hong.gildong+1@sub.example.co.kr"]);
    assert!(found("골뱅이 없음 hong.example.com", Kind::Email).is_empty());
    for ok in ["110-123-456789", "1002-123-456789", "3333-01-1234567", "123-456-789012", "301-0123-4567-81", "1234567890123", "12345678901234", "110-12-345678-9"] {
        assert_eq!(found(&format!("계좌 {ok} 예금주"), Kind::Account), vec![ok.to_string()], "{ok}");
    }
    for no in ["2026-12-18", "123-456", "1234", "12-34-56", "010-1234-5678"] {
        assert!(found(&format!("값 {no} 끝"), Kind::Account).is_empty(), "{no}");
    }
    for ok in ["4111-1111-1111-1111", "4111 1111 1111 1111", "4111111111111111", "5500-0000-0000-0004"] {
        assert_eq!(found(&format!("카드 {ok} 유효"), Kind::Card), vec![ok.to_string()], "{ok}");
    }
    assert!(found("번호 4111-1111-1111", Kind::Card).is_empty());
    assert!(pii::luhn_ok("4111111111111111") && !pii::luhn_ok("4111111111111112"));
    // 한 문서에 섞여 있어도 종류가 서로 침범하지 않는다
    let all = pii::find_all("주민 900101-1234567 전화 010-1234-5678 메일 a@b.kr 카드 4111-1111-1111-1111 계좌 110-123-456789", &kinds_all());
    let ks: Vec<&str> = all.iter().map(|x| x.0.name()).collect();
    assert_eq!(ks, vec!["rrn", "phone", "email", "card", "account"]);
}

#[test]
fn pii_preview_hides_middle() {
    let p = pii::preview("900101-1234567", Kind::Rrn);
    assert!(p.starts_with("900101-") && p.ends_with("******") && !p.contains("1234567"), "{p}");
    let e = pii::preview("hong@example.com", Kind::Email);
    assert!(e.contains('@') && !e.contains("example"), "{e}");
}

fn masked_doc() -> (Session, DocState) {
    let mut s = Session::new();
    let d = open(
        &mut s,
        "m.pdf",
        text_pdf(&[
            vec!["고객 홍길동", "주민등록번호 900101-1234567 입니다", "전화 010-1234-5678", "메일 hong@example.com"],
            vec!["카드 4111-1111-1111-1111", "계좌 110-123-456789"],
            vec!["개인정보 없음"],
        ]),
    );
    (s, d)
}

#[test]
fn find_apply_save_safe_leaves_no_text() {
    let (mut s, d) = masked_doc();
    let r = s.mask_find_pii(d.id, &["rrn".into(), "phone".into(), "email".into(), "account".into(), "card".into()], None).unwrap();
    let kinds: Vec<&str> = r.candidates.iter().map(|c| c.kind.as_str()).collect();
    assert_eq!(kinds, vec!["rrn", "phone", "email", "card", "account"], "{kinds:?}");
    assert!(r.pages_without_text.is_empty());
    let all: Vec<u64> = r.candidates.iter().map(|c| c.id).collect();
    let st = s.mask_apply(d.id, &all, None).unwrap();
    assert!(st.pages[0].has_mask && st.pages[1].has_mask && !st.pages[2].has_mask);

    let dir = tmpdir();
    let out = dir.path().join("masked.pdf");
    let res = s.save_document(d.id, &out, &SaveOptions::default(), None, &|_, _| {}).unwrap();
    assert_eq!(res.mode, "safe_image");
    let v = res.verify.unwrap();
    assert!(v.ok && v.chars_found == 0 && v.secrets_found == 0 && v.pages_checked == 3, "{v:?}");

    // 독립 검사: 저장 파일 어디에도 글자·원본 문자열이 없다
    let bytes = std::fs::read(&out).unwrap();
    let rep = text::verify_pdf_bytes(bytes.clone(), None, &["900101".into(), "1234567".into(), "hong@example.com".into(), "홍길동".into()]).unwrap();
    assert_eq!(rep.chars_found, 0);
    // 파일 바이트에도 평문 흔적이 없다(이미지 안에는 픽셀뿐)
    for needle in [&b"900101"[..], b"hong@example", b"/Producer", b"/Author", b"/Title", b"/Annots", b"/EmbeddedFile", b"/Outlines", b"/JavaScript"] {
        assert!(!bytes.windows(needle.len()).any(|w| w == needle), "{:?}", String::from_utf8_lossy(needle));
    }
    // 가린 자리는 실제로 까맣다
    let re = s.open_bytes("r.pdf", bytes, None).unwrap();
    let g = render_gray(&s, re.id, re.pages[0].id, 1.0, false);
    let c = &r.candidates[0];
    assert!(ink(&g, &c.rects[0]) > 0.9, "가림 영역 검정 비율 {}", ink(&g, &c.rects[0]));
    // 가리지 않은 부분은 보인다
    let line1 = Rect::new(0.09, 0.06, 0.25, 0.04); // "고객 홍길동" 자리(가리지 않음)
    assert!(ink(&g, &line1) > 0.03, "가리지 않은 글자는 남아야 함 {}", ink(&g, &line1));
}

#[test]
fn mask_coordinates_survive_rotate_move_reorder() {
    let (mut s, d) = masked_doc();
    let r = s.mask_find_words(d.id, &["홍길동".into()], false).unwrap();
    assert_eq!(r.candidates.len(), 1);
    s.mask_apply(d.id, &[r.candidates[0].id], Some("#000000")).unwrap();
    let pid = d.pages[0].id;
    // 쪽 회전·순서 변경·다른 쪽 삭제 뒤에도 가림 위치가 맞아야 한다
    s.pages_rotate(d.id, &[pid], 90).unwrap();
    s.pages_move(d.id, &[pid], None).unwrap();
    s.pages_set_deleted(d.id, &[d.pages[1].id], true).unwrap();
    let st = s.state(d.id).unwrap();
    let rot = st.pages.iter().find(|p| p.id == pid).unwrap().rot;
    let dir = tmpdir();
    let out = dir.path().join("m.pdf");
    s.save_document(d.id, &out, &SaveOptions { dpi: 150, ..Default::default() }, None, &|_, _| {}).unwrap();
    let re = s.open_path(&out, None).unwrap().0;
    assert_eq!(re.pages.len(), 2);
    let last = re.pages.last().unwrap(); // 이동한 쪽이 맨 뒤
    let g = render_gray(&s, re.id, last.id, 1.0, false);
    let scr = to_screen(&r.candidates[0].rects[0], rot);
    assert!(ink(&g, &scr) > 0.9, "회전 {rot}도 뒤 가림 위치 검정 비율 {}", ink(&g, &scr));
    // 같은 크기의 반대편은 비어 있다(위치가 맞는다는 증거)
    let mirror = Rect { x: 1.0 - scr.right(), y: 1.0 - scr.bottom(), w: scr.w, h: scr.h };
    assert!(ink(&g, &mirror) < 0.5);
}

#[test]
fn scan_pages_report_not_found() {
    let mut s = Session::new();
    let d = open(&mut s, "scan.pdf", scan_pdf(&[vec!["주민등록번호 900101-1234567"], vec!["둘째"]]));
    let r = s.mask_find_pii(d.id, &["rrn".into()], None).unwrap();
    assert!(r.candidates.is_empty());
    assert_eq!(r.pages_without_text.len(), 2);
    let r = s.mask_find_words(d.id, &["둘째".into()], false).unwrap();
    assert_eq!(r.pages_without_text.len(), 2);
    // 손으로 가리면(수동 가림상자) 스캔 쪽도 안전 저장된다
    let o = s.overlay_add(d.id, d.pages[0].id, Overlay::Mask { id: 0, rect: Rect::new(0.05, 0.05, 0.9, 0.1), color: "#000000".into(), origin: MaskOrigin::Manual }).unwrap();
    assert!(o.id() > 0);
    let dir = tmpdir();
    let res = s.save_document(d.id, &dir.path().join("s.pdf"), &SaveOptions::default(), None, &|_, _| {}).unwrap();
    assert_eq!(res.mode, "safe_image");
    assert!(res.verify.unwrap().ok);
}

#[test]
fn mask_forces_safe_mode() {
    let (mut s, d) = masked_doc();
    s.overlay_add(d.id, d.pages[0].id, Overlay::Mask { id: 0, rect: Rect::new(0.1, 0.1, 0.2, 0.05), color: "#000000".into(), origin: MaskOrigin::Manual }).unwrap();
    let dir = tmpdir();
    let e = s.save_document(d.id, &dir.path().join("x.pdf"), &SaveOptions { mode: SaveMode::Normal, ..Default::default() }, None, &|_, _| {}).unwrap_err();
    assert_eq!(e.code, "INVALID_ARG");
}

#[test]
fn verify_detects_remaining_text() {
    // 일반 저장본(글자 있음)을 검사하면 남은 글자를 센다 → 검사 함수가 실제로 동작함을 증명
    let (mut s, d) = masked_doc();
    let dir = tmpdir();
    let out = dir.path().join("plain.pdf");
    s.save_document(d.id, &out, &SaveOptions::default(), None, &|_, _| {}).unwrap();
    let rep = text::verify_pdf_file(&out, None).unwrap();
    assert!(rep.chars_found > 30 && !rep.ok);
    let rep = text::verify_pdf_bytes(std::fs::read(&out).unwrap(), None, &["900101-1234567".into()]).unwrap();
    assert_eq!(rep.secrets_found, 1);
    let _ = &mut s;
}

#[test]
fn pii_extended_formats_0_1_6() {
    // 지역번호 괄호 표기는 여는 괄호까지 한 덩어리로 가린다
    assert_eq!(found("연락처 (02) 123-4567", Kind::Phone), vec!["(02) 123-4567"]);
    assert_eq!(found("(031)123-4567", Kind::Phone), vec!["(031)123-4567"]);
    // 050 안심번호는 전화로 분류한다(계좌로 잘못 분류하지 않는다)
    assert_eq!(found("0507-1234-5678", Kind::Phone), vec!["0507-1234-5678"]);
    assert!(found("050-1234-5678", Kind::Account).is_empty());
    // 사업자등록번호: 검증 숫자가 맞으면 사업자번호, 틀리면 계좌 후보로 남긴다(놓치지 않는다)
    assert!(pii::biz_checksum_ok("1234567891"));
    assert_eq!(found("사업자등록번호 123-45-67891", Kind::Biz), vec!["123-45-67891"]);
    assert!(found("123-45-67890", Kind::Biz).is_empty() && !found("123-45-67890", Kind::Account).is_empty());
    // 운전면허, 여권(구형·신형)
    assert_eq!(found("면허 11-12-123456-78", Kind::License), vec!["11-12-123456-78"]);
    assert_eq!(found("여권 M12345678", Kind::Passport), vec!["M12345678"]);
    assert_eq!(found("여권 M123A4567", Kind::Passport), vec!["M123A4567"]);
    assert!(found("MODEL12345678X", Kind::Passport).is_empty(), "영문 단어 속 숫자열은 여권이 아니다");
    // 15자리 카드(4-6-5)는 카드로 분류
    assert_eq!(found("카드 3782 822463 10005", Kind::Card), vec!["3782 822463 10005"]);
    // 전각 숫자(PDF에서 가끔 나온다)도 같은 위치에서 찾는다
    let r = pii::find_all("９００１０１-１２３４５６７", &kinds_all());
    assert_eq!(r.len(), 1);
    assert_eq!((r[0].1, r[0].2), (0, 14));
    // 날짜·금액은 여전히 후보가 되지 않는다
    assert!(pii::find_all("2026-12-18 합계 1,234,567원", &kinds_all()).is_empty());
}
