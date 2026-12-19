mod common;
use common::*;
use modupdf_engine::pagetools::*;
use modupdf_engine::render::Fmt;
use modupdf_engine::testutil::*;
use modupdf_engine::types::*;
use modupdf_engine::*;

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 1.5
}

#[test]
fn resize_to_paper_and_scale_keep_text_and_orientation() {
    let mut s = Session::new();
    let d = open(&mut s, "t.pdf", text_pdf_sized(&[vec!["첫쪽 본문"], vec!["둘째쪽"]], 300.0, 400.0));
    let a4 = s.resize_document(d.id, None, &ResizeSpec { paper: "a4".into(), scale_pct: 100.0 }, "a4.pdf").unwrap();
    assert_eq!(a4.pages.len(), 2);
    assert!(near(a4.pages[0].w_pt, 595.28) && near(a4.pages[0].h_pt, 841.89), "{:?}", (a4.pages[0].w_pt, a4.pages[0].h_pt));
    let r = s.build_pdf(a4.id, &SaveOptions::default(), None, &|_, _| {}).unwrap();
    assert!(extract_all(r.bytes).contains("첫쪽 본문"));
    // 내용이 용지에 맞게 커졌다(300폭 -> 595폭에 맞춤): 첫 글자 위치가 원본보다 오른쪽/아래
    // 가로 쪽은 가로 용지
    let l = open(&mut s, "l.pdf", text_pdf_sized(&[vec!["가로"]], 400.0, 300.0));
    let la = s.resize_document(l.id, None, &ResizeSpec { paper: "a4".into(), scale_pct: 100.0 }, "la.pdf").unwrap();
    assert!(la.pages[0].w_pt > la.pages[0].h_pt);
    // 배율 50%
    let half = s.resize_document(d.id, None, &ResizeSpec { paper: "scale".into(), scale_pct: 50.0 }, "h.pdf").unwrap();
    assert!(near(half.pages[0].w_pt, 150.0) && near(half.pages[0].h_pt, 200.0));
    // 선택한 쪽만
    let one = s.resize_document(d.id, Some(&[d.pages[1].id]), &ResizeSpec { paper: "letter".into(), scale_pct: 100.0 }, "o.pdf").unwrap();
    assert_eq!(one.pages.len(), 1);
    assert!(near(one.pages[0].w_pt, 612.0));
    // 잘못된 값
    assert!(s.resize_document(d.id, None, &ResizeSpec { paper: "scale".into(), scale_pct: 5.0 }, "x.pdf").is_err());
    assert!(s.resize_document(d.id, None, &ResizeSpec { paper: "zz".into(), scale_pct: 100.0 }, "x.pdf").is_err());
}

#[test]
fn resize_content_scales_to_fill_paper_width() {
    let mut s = Session::new();
    let d = open(&mut s, "t.pdf", text_pdf_sized(&[vec!["가나다라마바사아자차카타파하"]], 300.0, 400.0));
    let a4 = s.resize_document(d.id, None, &ResizeSpec { paper: "a4".into(), scale_pct: 100.0 }, "a4.pdf").unwrap();
    let before = render_gray(&s, d.id, d.pages[0].id, 1.0, false);
    let after = render_gray(&s, a4.id, a4.pages[0].id, 1.0, false);
    let width_of_ink = |g: &image::GrayImage| -> f32 {
        let (w, h) = g.dimensions();
        let (mut lo, mut hi) = (w, 0);
        for y in 0..h {
            for x in 0..w {
                if g.get_pixel(x, y)[0] < 128 {
                    lo = lo.min(x);
                    hi = hi.max(x);
                }
            }
        }
        (hi.saturating_sub(lo)) as f32
    };
    let (bw, aw) = (width_of_ink(&before), width_of_ink(&after));
    assert!(aw > bw * 1.7, "글자 폭이 용지에 맞춰 커져야 합니다: {bw} -> {aw}");
}

#[test]
fn split_page_into_regions_is_undoable_and_respects_existing_crop() {
    let mut s = Session::new();
    let d = open(&mut s, "t.pdf", text_pdf(&[vec!["하나"], vec!["둘"]]));
    let p0 = d.pages[0].id;
    let (st, ids) = s.pages_split_regions(d.id, &[p0], 2, 1, false).unwrap();
    assert_eq!(st.pages.len(), 3);
    assert_eq!(ids.len(), 2);
    let (a, b) = (st.pages[0].crop.unwrap(), st.pages[1].crop.unwrap());
    assert!(near(a.l, 0.0) && near(a.r, 0.5) && near(b.l, 0.5) && near(b.r, 0.0), "{a:?} {b:?}");
    assert_eq!(st.pages[2].id, d.pages[1].id, "다른 쪽은 그대로");
    // 되돌리기
    let u = s.undo(d.id).unwrap();
    assert_eq!(u.pages.len(), 2);
    // 오른쪽에서 왼쪽으로 읽는 책
    let (st, _) = s.pages_split_regions(d.id, &[p0], 2, 1, true).unwrap();
    assert!(near(st.pages[0].crop.unwrap().l, 0.5), "rtl이면 오른쪽 칸이 먼저");
    s.undo(d.id).unwrap();
    // 이미 자른 쪽(좌우 10%)을 세로 2구역
    s.pages_crop(d.id, &[p0], Some(Margins { l: 0.1, t: 0.0, r: 0.1, b: 0.0 })).unwrap();
    let (st, _) = s.pages_split_regions(d.id, &[p0], 1, 2, false).unwrap();
    let (a, b) = (st.pages[0].crop.unwrap(), st.pages[1].crop.unwrap());
    assert!(near(a.l, 0.1) && near(a.r, 0.1) && near(a.t, 0.0) && near(a.b, 0.5) && near(b.t, 0.5) && near(b.b, 0.0), "{a:?} {b:?}");
    // 구역 안의 글자만 저장된 쪽에 보인다: 2x2로 나눠도 쪽 수만큼 저장
    assert!(s.pages_split_regions(d.id, &[p0], 1, 1, false).is_err());
    assert!(s.pages_split_regions(d.id, &[999999], 2, 1, false).is_err());
    let r = s.build_pdf(d.id, &SaveOptions::default(), None, &|_, _| {}).unwrap();
    assert_eq!(r.pages, 3);
}

fn outline_pdf() -> Vec<u8> {
    let mut objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /Outlines 7 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R 5 0 R 6 0 R] /Count 4 >>".into(),
    ];
    for _ in 0..4 {
        objs.push("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Resources << >> >>".into());
    }
    objs.push("<< /Type /Outlines /First 8 0 R /Last 9 0 R /Count 3 >>".into());
    objs.push("<< /Title (Intro) /Parent 7 0 R /Next 9 0 R /Dest [3 0 R /Fit] >>".into());
    objs.push("<< /Title (Body) /Parent 7 0 R /Prev 8 0 R /First 10 0 R /Last 10 0 R /Count 1 /Dest [5 0 R /Fit] >>".into());
    objs.push("<< /Title (Body-1) /Parent 9 0 R /Dest [6 0 R /Fit] >>".into());
    raw_pdf(&objs, "")
}

#[test]
fn chapters_follow_bookmarks_and_split_by_them() {
    let mut s = Session::new();
    let d = open(&mut s, "책.pdf", outline_pdf());
    let c1 = s.chapters(d.id, 1).unwrap();
    assert_eq!(c1.iter().map(|c| (c.title.as_str(), c.start)).collect::<Vec<_>>(), vec![("Intro", 1), ("Body", 3)]);
    let c2 = s.chapters(d.id, 2).unwrap();
    assert_eq!(c2.len(), 3);
    assert_eq!((c2[2].title.as_str(), c2[2].level, c2[2].start), ("Body-1", 2, 4));
    let parts = s.split_plan(d.id, &SplitSpec::Chapters { level: 1 }, &SaveOptions::default()).unwrap();
    assert_eq!(parts.len(), 2);
    assert_eq!(parts[0].page_ids.len(), 2);
    assert_eq!(parts[1].page_ids.len(), 2);
    assert!(parts[0].name.contains("01_Intro") && parts[1].name.contains("02_Body"), "{:?}", parts.iter().map(|p| &p.name).collect::<Vec<_>>());
    let parts2 = s.split_plan(d.id, &SplitSpec::Chapters { level: 2 }, &SaveOptions::default()).unwrap();
    assert_eq!(parts2.iter().map(|p| p.page_ids.len()).collect::<Vec<_>>(), vec![2, 1, 1]);
    // 쪽을 지워도 위치가 맞는다(1쪽 삭제 -> Intro는 2쪽 한 장)
    s.pages_set_deleted(d.id, &[d.pages[0].id], true).unwrap();
    let parts3 = s.split_plan(d.id, &SplitSpec::Chapters { level: 1 }, &SaveOptions::default()).unwrap();
    assert_eq!(parts3.iter().map(|p| p.page_ids.len()).collect::<Vec<_>>(), vec![1, 2]);
    // 목차가 없는 문서
    let n = open(&mut s, "n.pdf", text_pdf(&[vec!["본문"]]));
    assert!(s.split_plan(n.id, &SplitSpec::Chapters { level: 1 }, &SaveOptions::default()).is_err());
}

#[test]
fn extract_embedded_images_dedupes_and_skips_tiny() {
    let mut s = Session::new();
    let d = open(&mut s, "scan.pdf", scan_pdf(&[vec!["첫째"], vec!["둘째"], vec!["첫째"]]));
    let scan = s.image_scan(d.id, None, 50).unwrap();
    assert_eq!(scan.count, 3);
    assert_eq!(scan.unique, 2, "{scan:?}");
    assert_eq!(scan.pages_with_images, 3);
    let dir = tmpdir();
    let out = s.extract_images(d.id, None, dir.path(), 50, Fmt::Png).unwrap();
    assert_eq!(out.files.len(), 2, "{out:?}");
    assert_eq!(out.duplicates, 1);
    for f in &out.files {
        assert!(f.ends_with(".png"));
        let img = image::open(f).unwrap();
        assert!(img.width() >= 1000, "원본 해상도로 꺼냅니다: {}", img.width());
    }
    // 너무 작은 그림은 건너뜀(기준을 크게)
    let none = s.extract_images(d.id, None, dir.path(), 5000, Fmt::Png).unwrap();
    assert_eq!(none.files.len(), 0);
    assert_eq!(none.small, 3);
    // 글자만 있는 문서는 이미지가 없다
    let t = open(&mut s, "t.pdf", text_pdf(&[vec!["본문"]]));
    assert_eq!(s.image_scan(t.id, None, 50).unwrap().count, 0);
    // 선택한 쪽만
    let one = s.image_scan(d.id, Some(&[d.pages[1].id]), 50).unwrap();
    assert_eq!(one.count, 1);
}
