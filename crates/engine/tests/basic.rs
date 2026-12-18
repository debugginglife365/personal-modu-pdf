use modupdf_engine::testutil::*;
use modupdf_engine::*;

#[test]
fn open_render_text() {
    let bytes = text_pdf(&[vec!["안녕하세요 모두의 PDF", "second line"], vec!["둘째 쪽"]]);
    let mut s = Session::new();
    let st = s.open_bytes("a.pdf", bytes, None).unwrap();
    assert_eq!(st.pages.len(), 2);
    assert!((st.pages[0].w_pt - 595.0).abs() < 0.5);
    let png = s.render_page(st.id, st.pages[0].id, &render::RenderOpts { fmt: render::Fmt::Png, ..Default::default() }).unwrap();
    assert!(png.starts_with(b"\x89PNG"));
}
