use modupdf_engine::testutil::{text_pdf, write_tmp};
use modupdf_engine::Session;

fn open(s: &mut Session, dir: &std::path::Path, name: &str, n: usize) -> (u32, Vec<u64>) {
    let pages: Vec<Vec<&str>> = (0..n).map(|_| vec!["clip"]).collect();
    let p = write_tmp(dir, name, &text_pdf(&pages));
    let st = s.open_documents(&[p], &Default::default()).opened.remove(0);
    (st.id, st.pages.iter().map(|p| p.id).collect())
}

#[test]
fn copy_paste_between_documents_survives_closing_source() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = Session::new();
    let (a, _) = open(&mut s, dir.path(), "a.pdf", 4);
    let (b, ids) = open(&mut s, dir.path(), "b.pdf", 4);
    assert!(s.pages_paste(a, None, None).is_err());
    assert_eq!(s.pages_copy(b, &ids, None).unwrap().count, 4);
    s.close_document(b).unwrap();
    let (st, new) = s.pages_paste(a, None, None).unwrap();
    assert_eq!((st.pages.len(), new.len()), (8, 4));
    assert!(s.build_pdf(a, &serde_json::from_str("{}").unwrap(), None, &|_, _| {}).unwrap().pages == 8);
    assert_eq!(s.undo(a).unwrap().pages.len(), 4);
}

#[test]
fn paste_from_another_window_goes_through_pdf() {
    let dir = tempfile::tempdir().unwrap();
    let (mut one, mut two) = (Session::new(), Session::new());
    let (a, _) = open(&mut one, dir.path(), "a.pdf", 4);
    let (b, ids) = open(&mut two, dir.path(), "b.pdf", 4);
    let bytes = two.clip_pdf(b, &ids[1..3]).unwrap();
    let (st, new) = one.paste_pdf(a, None, bytes).unwrap();
    assert_eq!((st.pages.len(), new.len()), (6, 2));
}
