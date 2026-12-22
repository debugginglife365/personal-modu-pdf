mod common;
use common::*;
use image::{DynamicImage, Rgb, RgbImage};
use modupdf_engine::deskew::{detect, straighten};
use modupdf_engine::testutil::*;
use modupdf_engine::*;

fn lines() -> RgbImage {
    RgbImage::from_fn(800, 1100, |x, y| if (80..720).contains(&x) && (80..1000).contains(&y) && y % 40 < 8 && x % 23 < 17 { Rgb([0; 3]) } else { Rgb([255; 3]) })
}

#[test]
fn detects_and_corrects_both_directions() {
    for deg in [-6.0f32, -1.5, 2.3, 7.0] {
        // 반대로 바로 세우면 deg만큼 기운 그림이 된다
        let tilted = DynamicImage::ImageRgb8(straighten(&lines(), -deg));
        let found = detect(&tilted);
        assert!((found - deg).abs() < 0.2, "{deg}도를 {found}도로 잼");
        let fixed = DynamicImage::ImageRgb8(straighten(&tilted.to_rgb8(), found));
        assert!(detect(&fixed).abs() < 0.2);
    }
    assert!(detect(&DynamicImage::ImageRgb8(lines())).abs() < 0.1);
}

#[test]
fn page_is_replaced_and_undo_restores() {
    let mut s = Session::new();
    let d = open(&mut s, "a.pdf", text_pdf(&[vec!["첫째 줄 글자", "둘째 줄 글자"]]));
    let id = d.pages[0].id;
    let r = s.pages_deskew(d.id, &[id], Some(3.0)).unwrap();
    assert_eq!((r.fixed, r.straight, r.skipped), (1, 0, 0));
    assert_eq!(r.doc.pages[0].id, id);
    assert!(!s.page_text(d.id, id).unwrap().has_text_layer);
    s.undo(d.id).unwrap();
    assert!(s.page_text(d.id, id).unwrap().has_text_layer);
    assert!(s.pages_deskew(d.id, &[id], Some(30.0)).is_err());
}
