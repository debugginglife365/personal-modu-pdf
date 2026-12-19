mod common;
use common::*;
use modupdf_engine::docmgmt::read_info;
use modupdf_engine::testutil::*;
use modupdf_engine::tools::inspect_hidden_bytes;
use modupdf_engine::types::*;
use modupdf_engine::*;

fn build(s: &Session, d: u32, o: &SaveOptions) -> Vec<u8> {
    s.build_pdf(d, o, None, &|_, _| {}).unwrap().bytes
}

#[test]
fn doc_info_is_read_but_not_copied_unless_chosen() {
    let mut s = Session::new();
    let d = open(&mut s, "h.pdf", hidden_stuff_pdf());
    let info = s.doc_info(d.id).unwrap();
    assert_eq!(info.title, "Secret Title");
    assert_eq!(info.author, "홍길동");
    // 기본 저장: 작성자·제목을 새 파일로 옮기지 않는다
    let out = read_info(&build(&s, d.id, &SaveOptions::default()), None).unwrap();
    assert!(out.title.is_empty() && out.author.is_empty(), "{out:?}");
    // 고른 정보만 넣는다(한글 포함)
    let want = DocInfo { title: "계약서 (최종)".into(), author: "김철수".into(), keywords: "a,b".into(), ..Default::default() };
    let b = build(&s, d.id, &SaveOptions { info: Some(want.clone()), ..Default::default() });
    let got = read_info(&b, None).unwrap();
    assert_eq!(got.title, want.title);
    assert_eq!(got.author, want.author);
    assert_eq!(got.keywords, "a,b");
    assert!(got.mod_date.starts_with("D:20"), "{got:?}");
    assert!(!got.creation_date.is_empty());
    // 숨은 요소 제거와 함께 주면 정리가 우선
    let b2 = build(&s, d.id, &SaveOptions { info: Some(want), strip_hidden: true, ..Default::default() });
    assert!(read_info(&b2, None).unwrap().title.is_empty());
}

#[test]
fn doc_info_survives_encryption_and_title_name() {
    let mut s = Session::new();
    let d = open(&mut s, "h.pdf", hidden_stuff_pdf());
    assert_eq!(s.title_file_name(d.id).unwrap().as_deref(), Some("Secret Title.pdf"));
    let plain = open(&mut s, "p.pdf", text_pdf(&[vec!["본문"]]));
    assert_eq!(s.title_file_name(plain.id).unwrap(), None);
    if !qpdf::available() {
        return;
    }
    let want = DocInfo { title: "비밀/문서:1".into(), ..Default::default() };
    let b = build(&s, plain.id, &SaveOptions { info: Some(want), password: Some(Passwords { user: "pw1234".into(), owner: "pw1234".into() }), ..Default::default() });
    let doc = rt::pdfium().unwrap().load_pdf_from_byte_slice(&b, Some("pw1234")).unwrap();
    assert!(doc.metadata().iter().any(|t| t.value() == "비밀/문서:1"));
}

#[test]
fn strip_annotations_removes_all_notes() {
    let mut s = Session::new();
    let d = open(&mut s, "h.pdf", hidden_stuff_pdf());
    let with = build(&s, d.id, &SaveOptions::default());
    assert!(inspect_hidden_bytes(with, None).unwrap().annotations >= 1);
    let none = build(&s, d.id, &SaveOptions { strip_annotations: true, ..Default::default() });
    assert_eq!(inspect_hidden_bytes(none, None).unwrap().annotations, 0);
}

fn show_encryption(bytes: &[u8]) -> String {
    let f = qpdf::TempFile::new("perm-test");
    f.write(bytes).unwrap();
    let out = std::process::Command::new(qpdf::find().unwrap()).arg("--show-encryption").arg(f.path()).output().unwrap();
    String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr)
}

#[test]
fn permissions_restrict_print_and_copy_but_open_without_password() {
    if !qpdf::available() {
        return;
    }
    let mut s = Session::new();
    let d = open(&mut s, "t.pdf", text_pdf(&[vec!["본문"]]));
    let perms = |p, c, e| Permissions { allow_print: p, allow_copy: c, allow_edit: e };
    let pw = || Some(Passwords { user: String::new(), owner: "소유자1234".into() });
    let locked = build(&s, d.id, &SaveOptions { permissions: Some(perms(false, false, false)), password: pw(), ..Default::default() });
    // 열기 암호 없이 열린다
    let doc = rt::pdfium().unwrap().load_pdf_from_byte_slice(&locked, None).unwrap();
    assert_eq!(doc.pages().len(), 1);
    let e = show_encryption(&locked);
    assert!(e.contains("print high resolution: not allowed"), "{e}");
    assert!(e.contains("extract for any purpose: not allowed"), "{e}");
    assert!(e.contains("modify anything: not allowed"), "{e}");
    // 일부만 허용
    let some = build(&s, d.id, &SaveOptions { permissions: Some(perms(true, false, false)), password: pw(), ..Default::default() });
    let e2 = show_encryption(&some);
    assert!(e2.contains("print high resolution: allowed"), "{e2}");
    assert!(e2.contains("extract for any purpose: not allowed"), "{e2}");
    // 모두 허용하면 제한 없음
    let all = build(&s, d.id, &SaveOptions { permissions: Some(perms(true, true, true)), password: pw(), ..Default::default() });
    let e3 = show_encryption(&all);
    assert!(e3.contains("extract for any purpose: allowed") && e3.contains("modify anything: allowed"), "{e3}");
    // 권한 암호 없이는 만들 수 없다
    let e = s.build_pdf(d.id, &SaveOptions { permissions: Some(perms(false, false, false)), ..Default::default() }, None, &|_, _| {}).err().unwrap();
    assert!(e.message.contains("권한 암호"), "{}", e.message);
}

#[test]
fn stamp_other_pdf_on_all_or_first_pages() {
    if !qpdf::available() {
        return;
    }
    let dir = tmpdir();
    let other = write_tmp(dir.path(), "letter.pdf", &text_pdf(&[vec!["겹침문서"], vec!["둘째"]]));
    let mut s = Session::new();
    let d = open(&mut s, "t.pdf", text_pdf(&[vec!["본문하나"], vec!["본문둘"], vec!["본문셋"]]));
    let page_texts = |b: Vec<u8>| -> Vec<String> {
        let doc = rt::pdfium().unwrap().load_pdf_from_byte_vec(b, None).unwrap();
        (0..doc.pages().len()).map(|i| doc.pages().get(i).unwrap().text().unwrap().all()).collect()
    };
    let st = |first_only, under| PdfStamp { path: other.display().to_string(), page: 1, under, first_only };
    let all = page_texts(build(&s, d.id, &SaveOptions { stamp: Some(st(false, false)), ..Default::default() }));
    assert_eq!(all.len(), 3);
    assert!(all.iter().all(|t| t.contains("겹침문서")), "{all:?}");
    assert!(all[1].contains("본문둘"));
    let first = page_texts(build(&s, d.id, &SaveOptions { stamp: Some(st(true, true)), ..Default::default() }));
    assert!(first[0].contains("겹침문서") && !first[1].contains("겹침문서") && first[2].contains("본문셋"), "{first:?}");
    // 겹칠 PDF의 둘째 쪽을 모든 쪽에
    let p2 = PdfStamp { path: other.display().to_string(), page: 2, under: false, first_only: false };
    let two = page_texts(build(&s, d.id, &SaveOptions { stamp: Some(p2), ..Default::default() }));
    assert!(two.iter().all(|t| t.contains("둘째")), "{two:?}");
}
