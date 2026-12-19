mod common;
use common::*;
use modupdf_engine::batch::*;
use modupdf_engine::testutil::*;
use modupdf_engine::tools::inspect_hidden_bytes;
use modupdf_engine::types::*;
use modupdf_engine::*;
use std::collections::HashMap;

#[test]
fn compare_aligns_inserted_page_and_finds_word_changes() {
    let mut s = Session::new();
    let a = open(&mut s, "a.pdf", text_pdf(&[vec!["첫째 쪽 본문입니다"], vec!["둘째 쪽 계약금 100만원 지급"], vec!["셋째 쪽 끝"]]));
    let b = open(&mut s, "b.pdf", text_pdf(&[vec!["첫째 쪽 본문입니다"], vec!["완전히 새로 끼운 별도 안내문"], vec!["둘째 쪽 계약금 200만원 지급"], vec!["셋째 쪽 끝"]]));
    let r = s.compare_documents(a.id, b.id).unwrap();
    assert_eq!((r.pages_a, r.pages_b), (3, 4));
    assert_eq!((r.same, r.changed, r.added_pages, r.removed_pages), (2, 1, 1, 0), "{:?}", r.rows);
    let ins = r.rows.iter().find(|x| x.status == "added").unwrap();
    assert_eq!((ins.a, ins.b), (None, Some(2)));
    let ch = r.rows.iter().find(|x| x.status == "changed").unwrap();
    assert_eq!((ch.a, ch.b), (Some(2), Some(3)));
    assert!(ch.added >= 1 && ch.removed >= 1);
    // 상세: 바뀐 단어가 표시되고 그림 차이가 나온다
    let d = s.compare_detail(a.id, b.id, ch.a, ch.b).unwrap();
    assert!(d.text_a.iter().any(|t| t.op == "del" && t.t.contains("100")), "{:?}", d.text_a);
    assert!(d.text_b.iter().any(|t| t.op == "ins" && t.t.contains("200")), "{:?}", d.text_b);
    assert!(d.text_a.iter().any(|t| t.op == "eq"));
    assert!(d.image.as_deref().unwrap_or("").starts_with("data:image/png;base64,"));
    assert!(d.pixel > 0.0);
}

#[test]
fn compare_identical_and_scans() {
    let mut s = Session::new();
    let a = open(&mut s, "a.pdf", text_pdf(&[vec!["같은 문서"], vec!["둘째"]]));
    let b = open(&mut s, "b.pdf", text_pdf(&[vec!["같은 문서"], vec!["둘째"]]));
    let r = s.compare_documents(a.id, b.id).unwrap();
    assert_eq!((r.same, r.changed, r.added_pages, r.removed_pages), (2, 0, 0, 0), "{:?}", r.rows);
    // 스캔(글자 없음): 그림으로 비교
    let x = open(&mut s, "x.pdf", scan_pdf(&[vec!["가나다"], vec!["같은쪽"]]));
    let y = open(&mut s, "y.pdf", scan_pdf(&[vec!["가나다 추가됨 글자들이 많이"], vec!["같은쪽"]]));
    let r = s.compare_documents(x.id, y.id).unwrap();
    assert_eq!(r.rows.len(), 2, "{:?}", r.rows);
    assert_eq!(r.rows[0].status, "changed", "{:?}", r.rows);
    assert_eq!(r.rows[1].status, "same", "{:?}", r.rows);
    assert!(r.rows[0].pixel.unwrap() > 0.0015);
    // 지운 쪽은 비교에서 빠진다
    s.pages_set_deleted(b.id, &[b.pages[1].id], true).unwrap();
    let r = s.compare_documents(a.id, b.id).unwrap();
    assert_eq!((r.same, r.removed_pages), (1, 1));
}

#[test]
fn batch_processes_each_file_and_reports_failures() {
    let dir = tmpdir();
    let out = tmpdir();
    let p1 = write_tmp(dir.path(), "계약서.pdf", &text_pdf(&[vec!["본문 하나"], vec!["둘"]]));
    let p2 = write_tmp(dir.path(), "제목문서.pdf", &hidden_stuff_pdf());
    let bad = write_tmp(dir.path(), "깨짐.pdf", b"not a pdf at all");
    let before = std::fs::read(&p1).unwrap();
    let mut s = Session::new();
    let seen = std::cell::RefCell::new(vec![]);
    let spec = BatchSpec { options: SaveOptions { strip_hidden: true, ..Default::default() }, suffix: "_정리".into(), rotate: Some(90), name_from_title: false };
    let items = s.batch_run(&[p1.clone(), p2.clone(), bad.clone()], &spec, out.path(), &HashMap::new(), &|i, t, n| seen.borrow_mut().push((i, t, n.to_string())));
    assert_eq!(items.len(), 3);
    assert!(items[0].ok && items[1].ok, "{items:?}");
    assert!(!items[2].ok && items[2].error.is_some());
    assert!(items[0].output.as_deref().unwrap().ends_with("계약서_정리.pdf"));
    assert_eq!(items[0].pages, 2);
    // 숨은 요소가 지워졌고 회전됐다
    let o2 = std::fs::read(items[1].output.as_ref().unwrap()).unwrap();
    let rep = inspect_hidden_bytes(o2, None).unwrap();
    assert_eq!((rep.attachments, rep.annotations), (0, 0));
    let o1 = std::fs::read(items[0].output.as_ref().unwrap()).unwrap();
    let doc = rt::pdfium().unwrap().load_pdf_from_byte_vec(o1, None).unwrap();
    assert_eq!(doc.pages().get(0).unwrap().rotation().unwrap(), pdfium_render::prelude::PdfPageRenderRotation::Degrees90);
    // 원본은 그대로, 열린 문서는 남지 않는다
    assert_eq!(std::fs::read(&p1).unwrap(), before);
    assert!(s.list_documents().is_empty());
    // 진행 알림: 파일마다 + 마지막
    let v = seen.borrow();
    assert_eq!(v.first().unwrap().0, 0);
    assert_eq!(v.last().unwrap().0, 3);
    // 같은 폴더에 다시 하면 덮어쓰지 않고 번호를 붙인다
    let again = s.batch_run(&[p1.clone()], &spec, out.path(), &HashMap::new(), &|_, _, _| {});
    assert!(again[0].output.as_deref().unwrap().contains("계약서_정리 (2).pdf"), "{:?}", again[0].output);
}

#[test]
fn batch_title_names_encrypted_inputs_and_permissions() {
    if !qpdf::available() {
        return;
    }
    let dir = tmpdir();
    let out = tmpdir();
    let plain = text_pdf(&[vec!["본문"]]);
    let enc = encrypted_pdf(&plain, "열쇠1234").unwrap();
    let pe = write_tmp(dir.path(), "잠김.pdf", &enc);
    let pt = write_tmp(dir.path(), "아무이름.pdf", &hidden_stuff_pdf());
    let mut s = Session::new();
    let spec = BatchSpec { options: SaveOptions::default(), suffix: "".into(), rotate: None, name_from_title: true };
    // 암호 없이: 실패 / 있으면 성공
    let r = s.batch_run(&[pe.clone()], &spec, out.path(), &HashMap::new(), &|_, _, _| {});
    assert!(!r[0].ok, "{r:?}");
    let mut pw = HashMap::new();
    pw.insert(pe.display().to_string(), "열쇠1234".to_string());
    let r = s.batch_run(&[pe.clone()], &spec, out.path(), &pw, &|_, _, _| {});
    assert!(r[0].ok, "{r:?}");
    // 제목이 있으면 제목으로 이름을 짓는다
    let r = s.batch_run(&[pt], &spec, out.path(), &HashMap::new(), &|_, _, _| {});
    assert!(r[0].output.as_deref().unwrap().ends_with("Secret Title.pdf"), "{:?}", r[0].output);
    // 권한 제한을 일괄로
    let locked = BatchSpec { options: SaveOptions { permissions: Some(Permissions { allow_print: true, allow_copy: false, allow_edit: false }), password: Some(Passwords { user: String::new(), owner: "소유자1234".into() }), ..Default::default() }, suffix: "_권한".into(), rotate: None, name_from_title: false };
    let p1 = write_tmp(dir.path(), "a.pdf", &plain);
    let r = s.batch_run(&[p1], &locked, out.path(), &HashMap::new(), &|_, _, _| {});
    assert!(r[0].ok, "{r:?}");
    let bytes = std::fs::read(r[0].output.as_ref().unwrap()).unwrap();
    assert!(bytes.windows(8).any(|w| w == b"/Encrypt"));
}
