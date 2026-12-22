mod common;
use common::*;
use modupdf_engine::session::{BlankSize, RepeatTarget};
use modupdf_engine::testutil::*;
use modupdf_engine::types::*;
use modupdf_engine::*;

fn sample() -> Vec<u8> {
    text_pdf(&[
        vec!["안녕하세요 모두의 PDF", "연락처 010-1234-5678 입니다", "주민등록번호 900101-1234567"],
        vec!["둘째 쪽 내용", "이메일 hong@example.com"],
        vec!["셋째 쪽"],
    ])
}

#[test]
fn search_and_words_korean() {
    let mut s = Session::new();
    let d = open(&mut s, "a.pdf", sample());
    let r = s.search_text(d.id, "모두의", false).unwrap();
    assert_eq!(r.hits.len(), 1);
    assert_eq!(r.hits[0].page_id, d.pages[0].id);
    let t = s.page_text(d.id, d.pages[0].id).unwrap();
    assert!(t.has_text_layer);
    assert!(t.words.iter().any(|w| w.t == "모두의"));
    // 대소문자 무시
    assert_eq!(s.search_text(d.id, "pdf", false).unwrap().hits.len(), 1);
    assert_eq!(s.search_text(d.id, "pdf", true).unwrap().hits.len(), 0);
}

#[test]
fn text_rects_match_render_for_all_rotations() {
    // /Rotate(고유 회전)과 사용자 회전 모두에서 글자 상자가 실제 그려진 위치와 맞아야 한다
    for r0 in [0u16, 90, 180, 270] {
        for extra in [0i32, 90, 180, -90] {
            let bytes = rotated_pdf(&[vec!["가나다라마바사 ABC 테스트 문장입니다"]], &[r0]);
            let mut s = Session::new();
            let d = open(&mut s, "r.pdf", bytes);
            let pid = d.pages[0].id;
            let d = if extra != 0 { s.pages_rotate(d.id, &[pid], extra).unwrap() } else { d };
            let rot = d.pages[0].rot;
            let hit = &s.search_text(d.id, "테스트", false).unwrap().hits[0];
            let scr = to_screen(&hit.rects[0], rot);
            let img = render_gray(&s, d.id, pid, 1.5, false);
            // 정확한 위치에서는 글자가 보이고, 같은 크기의 반대편(좌우·상하 반전)에는 없어야 한다
            let inside = ink(&img, &scr);
            let mirror = Rect { x: 1.0 - scr.right(), y: 1.0 - scr.bottom(), w: scr.w, h: scr.h };
            assert!(inside > 0.08, "r0={r0} extra={extra} inside={inside} rect={scr:?}");
            assert!(ink(&img, &mirror) < 0.01, "r0={r0} extra={extra} mirror={}", ink(&img, &mirror));
        }
    }
}

#[test]
fn page_edit_ops_and_undo() {
    let mut s = Session::new();
    let d = open(&mut s, "a.pdf", sample());
    let ids: Vec<u64> = d.pages.iter().map(|p| p.id).collect();
    // 삭제·복원
    let d1 = s.pages_set_deleted(d.id, &[ids[1]], true).unwrap();
    assert!(d1.pages[1].deleted);
    assert_eq!(s.list_documents()[0].page_count, 2);
    let d2 = s.pages_set_deleted(d.id, &[ids[1]], false).unwrap();
    assert!(!d2.pages[1].deleted);
    // 회전
    let d3 = s.pages_rotate(d.id, &[ids[0], ids[2]], 90).unwrap();
    assert_eq!((d3.pages[0].rot, d3.pages[2].rot), (90, 90));
    let d3 = s.pages_rotate(d.id, &[ids[0]], -90).unwrap();
    assert_eq!(d3.pages[0].rot, 0);
    // 이동: 3쪽을 맨 앞으로
    let d4 = s.pages_move(d.id, &[ids[2]], Some(ids[0])).unwrap();
    assert_eq!(d4.pages.iter().map(|p| p.id).collect::<Vec<_>>(), vec![ids[2], ids[0], ids[1]]);
    // 여러 쪽 이동은 상대 순서 유지
    let d5 = s.pages_move(d.id, &[ids[0], ids[2]], None).unwrap();
    assert_eq!(d5.pages.iter().map(|p| p.id).collect::<Vec<_>>(), vec![ids[1], ids[2], ids[0]]);
    // 복제
    let (d6, newids) = s.pages_duplicate(d.id, &[ids[1]]).unwrap();
    assert_eq!(d6.pages.len(), 4);
    assert_eq!(d6.pages[1].id, newids[0]);
    assert_ne!(newids[0], ids[1]);
    // 빈 쪽: 같은 크기
    let (d7, bl) = s.pages_insert_blank(d.id, Some(ids[2]), 2, BlankSize::Same, Some(ids[0])).unwrap();
    assert_eq!(d7.pages.len(), 6);
    let b = d7.pages.iter().find(|p| p.id == bl[0]).unwrap();
    assert!((b.w_pt - 595.0).abs() < 1.0);
    // 실행 취소 7번 → 처음 상태
    let mut st = s.state(d.id).unwrap();
    while st.can_undo {
        st = s.undo(d.id).unwrap();
    }
    assert_eq!(st.pages.iter().map(|p| p.id).collect::<Vec<_>>(), ids);
    assert!(st.pages.iter().all(|p| p.rot == 0 && !p.deleted));
    let st = s.redo(d.id).unwrap();
    assert!(st.pages[1].deleted);
    // 잘못된 id
    assert_eq!(s.pages_rotate(d.id, &[99999], 90).unwrap_err().code, "NO_SUCH_PAGE");
    assert_eq!(s.pages_rotate(d.id, &[ids[0]], 45).unwrap_err().code, "INVALID_ARG");
}

#[test]
fn merge_insert_and_save_roundtrip() {
    let mut s = Session::new();
    let a = open(&mut s, "a.pdf", sample());
    let b = open(&mut s, "b.pdf", text_pdf(&[vec!["합칠 문서 첫 쪽"], vec!["합칠 문서 둘째 쪽"]]));
    let (st, ids) = s.pages_insert_from_doc(a.id, Some(a.pages[1].id), b.id, None).unwrap();
    assert_eq!(st.pages.len(), 5);
    assert_eq!(st.pages[1].id, ids[0]);
    // 원본(b)은 그대로
    assert_eq!(s.state(b.id).unwrap().pages.len(), 2);
    let m = s.documents_merge(&[a.id, b.id], "합본.pdf").unwrap();
    assert_eq!(m.pages.len(), 5 + 2);
    let dir = tmpdir();
    let out = dir.path().join("merged.pdf");
    let r = s.save_document(m.id, &out, &SaveOptions::default(), None, &|_, _| {}).unwrap();
    assert_eq!(r.pages, 7);
    assert_eq!(r.mode, "normal");
    let txt = extract_all(std::fs::read(&out).unwrap());
    assert!(txt.contains("합칠 문서 둘째 쪽") && txt.contains("모두의"));
    // 저장 결과를 다시 열어 쪽 수 확인
    let re = s.open_path(&out, None).unwrap().0;
    assert_eq!(re.pages.len(), 7);
    // 원본 덮어쓰기 금지
    let p = dir.path().join("src.pdf");
    std::fs::write(&p, sample()).unwrap();
    let (opened, _) = s.open_path(&p, None).unwrap();
    let e = s.save_document(opened.id, &p, &SaveOptions::default(), None, &|_, _| {}).unwrap_err();
    assert_eq!(e.code, "WOULD_OVERWRITE_SOURCE");
}

#[test]
fn deleted_pages_are_not_saved_and_extract_selection() {
    let mut s = Session::new();
    let d = open(&mut s, "a.pdf", sample());
    s.pages_set_deleted(d.id, &[d.pages[1].id], true).unwrap();
    let dir = tmpdir();
    let out = dir.path().join("o.pdf");
    let r = s.save_document(d.id, &out, &SaveOptions::default(), None, &|_, _| {}).unwrap();
    assert_eq!(r.pages, 2);
    let txt = extract_all(std::fs::read(&out).unwrap());
    assert!(!txt.contains("둘째 쪽 내용"));
    let out2 = dir.path().join("sel.pdf");
    let r = s.save_document(d.id, &out2, &SaveOptions::default(), Some(&[d.pages[2].id]), &|_, _| {}).unwrap();
    assert_eq!(r.pages, 1);
}

#[test]
fn overlays_text_image_highlight_check_saved_and_rendered() {
    let mut s = Session::new();
    let d = open(&mut s, "a.pdf", sample());
    let pid = d.pages[2].id;
    // 도장 이미지(빨강 사각형)
    let mut im = image::RgbaImage::from_pixel(40, 40, image::Rgba([255, 0, 0, 255]));
    for x in 0..40 {
        im.put_pixel(x, 0, image::Rgba([0, 0, 0, 255]));
    }
    let mut png = vec![];
    image::DynamicImage::ImageRgba8(im).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    let info = s.image_register(&png).unwrap();
    s.overlay_add(d.id, pid, Overlay::Image { id: 0, rect: Rect::new(0.6, 0.6, 0.2, 0.15), image_id: info.image_id, opacity: 1.0, kind: ImageKind::Stamp }).unwrap();
    s.overlay_add(d.id, pid, Overlay::Text { id: 0, rect: Rect::new(0.1, 0.4, 0.6, 0.1), text: "서명 확인 2026-12-18".into(), font_size_pt: 18.0, color: "#0000ff".into(), bold: false, align: Align::Left, kind: TextKind::Date }).unwrap();
    s.overlay_add(d.id, pid, Overlay::Highlight { id: 0, rect: Rect::new(0.08, 0.08, 0.3, 0.04), color: "#ffe600".into(), opacity: 0.4 }).unwrap();
    s.overlay_add(d.id, pid, Overlay::Check { id: 0, rect: Rect::new(0.1, 0.8, 0.08, 0.06), color: "#00aa00".into() }).unwrap();
    // 미리보기 렌더(ov=1)
    let img = s.render_image(d.id, pid, &render::RenderOpts { scale: Some(1.0), overlays: true, ..Default::default() }).unwrap().to_rgb8();
    let px = img.get_pixel((0.7 * 595.0) as u32, (0.68 * 842.0) as u32);
    assert!(px[0] > 200 && px[1] < 60, "도장 빨강이어야 함: {px:?}");
    // 저장(일반): 글자가 PDF에 실제 글자로 들어가고 추출된다
    let dir = tmpdir();
    let out = dir.path().join("o.pdf");
    let r = s.save_document(d.id, &out, &SaveOptions::default(), Some(&[pid]), &|_, _| {}).unwrap();
    assert_eq!(r.mode, "normal");
    let bytes = std::fs::read(&out).unwrap();
    let txt = extract_all(bytes.clone());
    assert!(txt.contains("서명 확인 2026-12-18"), "추출: {txt:?}");
    // 저장본을 열어 다시 렌더해도 도장이 같은 자리에 있다
    let re = s.open_bytes("o.pdf", bytes, None).unwrap();
    let g = s.render_image(re.id, re.pages[0].id, &render::RenderOpts { scale: Some(1.0), ..Default::default() }).unwrap().to_rgb8();
    let px = g.get_pixel((0.7 * 595.0) as u32, (0.68 * 842.0) as u32);
    assert!(px[0] > 200 && px[1] < 60, "저장본 도장: {px:?}");
    // 글자 파란색 확인(글자 상자 안에 파란 점)
    let mut blue = 0;
    for y in (0.4 * 842.0) as u32..(0.5 * 842.0) as u32 {
        for x in (0.1 * 595.0) as u32..(0.7 * 595.0) as u32 {
            let p = g.get_pixel(x, y);
            if p[2] > 150 && p[0] < 100 && p[1] < 100 {
                blue += 1;
            }
        }
    }
    assert!(blue > 100, "파란 글자 픽셀 {blue}");
}

#[test]
fn overlays_on_rotated_page_land_in_same_spot() {
    // /Rotate 90 + 사용자 회전 후에도 오버레이는 기본 쪽 기준 같은 곳에 붙는다
    for r0 in [0u16, 90, 270] {
        let mut s = Session::new();
        let d = open(&mut s, "r.pdf", rotated_pdf(&[vec!["본문"]], &[r0]));
        let pid = d.pages[0].id;
        s.overlay_add(d.id, pid, Overlay::Highlight { id: 0, rect: Rect::new(0.5, 0.5, 0.3, 0.1), color: "#000000".into(), opacity: 1.0 }).unwrap();
        let d = s.pages_rotate(d.id, &[pid], 90).unwrap();
        let scr = to_screen(&Rect::new(0.5, 0.5, 0.3, 0.1), d.pages[0].rot);
        let img = render_gray(&s, d.id, pid, 1.0, true);
        assert!(ink(&img, &scr) > 0.95, "r0={r0}: {}", ink(&img, &scr));
    }
}

#[test]
fn watermark_and_page_numbers() {
    let mut s = Session::new();
    let d = open(&mut s, "a.pdf", sample());
    let dir = tmpdir();
    let out = dir.path().join("w.pdf");
    let opts = SaveOptions {
        watermark: Some(Watermark { text: "사본 확인용".into(), font_size_pt: 60.0, color: "#808080".into(), opacity: 0.3, angle_deg: 45.0 }),
        page_numbers: Some(PageNumbers { position: NumPos::BottomCenter, format: "{n} / {total}".into(), start_at: 1, font_size_pt: 10.0, color: "#000000".into() }),
        ..Default::default()
    };
    s.save_document(d.id, &out, &opts, None, &|_, _| {}).unwrap();
    let txt = extract_all(std::fs::read(&out).unwrap());
    assert!(txt.contains("1 / 3") && txt.contains("3 / 3"), "{txt:?}");
    assert!(txt.contains("사본 확인용"));
}

#[test]
fn crop_and_adjust_render_and_save() {
    let mut s = Session::new();
    let d = open(&mut s, "a.pdf", sample());
    let pid = d.pages[0].id;
    let d = s.pages_crop(d.id, &[pid], Some(Margins { l: 0.1, t: 0.1, r: 0.1, b: 0.5 })).unwrap();
    let img = s.render_image(d.id, pid, &render::RenderOpts { scale: Some(1.0), ..Default::default() }).unwrap();
    assert!((img.width() as f32 - 595.0 * 0.8).abs() < 2.0 && (img.height() as f32 - 842.0 * 0.4).abs() < 2.0, "{}x{}", img.width(), img.height());
    let dir = tmpdir();
    let out = dir.path().join("c.pdf");
    s.save_document(d.id, &out, &SaveOptions::default(), Some(&[pid]), &|_, _| {}).unwrap();
    let re = s.open_path(&out, None).unwrap().0;
    assert!((re.pages[0].w_pt - 595.0 * 0.8).abs() < 2.0 && (re.pages[0].h_pt - 842.0 * 0.4).abs() < 2.0, "{}x{}", re.pages[0].w_pt, re.pages[0].h_pt);
    // 보정: 2값화 → 결과 쪽이 이미지로 바뀌고 픽셀이 흑백뿐
    let d = s.pages_adjust(d.id, &[pid], Some(Adjust { brightness: 0.0, contrast: 0.3, grayscale: true, threshold: true })).unwrap();
    let out2 = dir.path().join("t.pdf");
    s.save_document(d.id, &out2, &SaveOptions::default(), Some(&[pid]), &|_, _| {}).unwrap();
    let re2 = s.open_path(&out2, None).unwrap().0;
    let g = render_gray(&s, re2.id, re2.pages[0].id, 1.0, false);
    let mid = g.pixels().filter(|p| p[0] > 60 && p[0] < 200).count();
    assert!((mid as f32) < g.pixels().count() as f32 * 0.05, "회색 픽셀이 너무 많음 {mid}");
}

#[test]
fn overlay_repeat_all_pages() {
    let mut s = Session::new();
    let d = open(&mut s, "a.pdf", sample());
    let o = s.overlay_add(d.id, d.pages[0].id, Overlay::Mask { id: 0, rect: Rect::new(0.1, 0.1, 0.2, 0.05), color: "#000000".into(), origin: MaskOrigin::Manual }).unwrap();
    let done = s.overlay_repeat(d.id, d.pages[0].id, o.id(), RepeatTarget::All).unwrap();
    assert_eq!(done.len(), 2);
    let st = s.state(d.id).unwrap();
    assert!(st.pages.iter().all(|p| p.has_mask && p.overlays.len() == 1));
    // 한 번의 실행 취소로 반복 전체 취소
    let st = s.undo(d.id).unwrap();
    assert_eq!(st.pages.iter().filter(|p| p.has_mask).count(), 1);
}

#[test]
fn split_plans() {
    let mut s = Session::new();
    let pages: Vec<Vec<&str>> = (0..7).map(|i| vec![["가", "나", "다", "라", "마", "바", "사"][i]]).collect();
    let d = open(&mut s, "책.pdf", text_pdf(&pages));
    let o = SaveOptions::default();
    let p = s.split_plan(d.id, &SplitSpec::Ranges { ranges: "1-3, 5, 7-".into() }, &o).unwrap();
    assert_eq!(p.iter().map(|x| x.page_ids.len()).collect::<Vec<_>>(), vec![3, 1, 1]);
    let p = s.split_plan(d.id, &SplitSpec::EveryN { n: 3 }, &o).unwrap();
    assert_eq!(p.iter().map(|x| x.page_ids.len()).collect::<Vec<_>>(), vec![3, 3, 1]);
    assert!(p[0].name.starts_with("책_") && p[0].name.ends_with(".pdf"));
    let p = s.split_plan(d.id, &SplitSpec::Single, &o).unwrap();
    assert_eq!(p.len(), 7);
    assert!(s.split_plan(d.id, &SplitSpec::Ranges { ranges: "1-9".into() }, &o).is_err());
    assert!(s.split_plan(d.id, &SplitSpec::Ranges { ranges: "3-1".into() }, &o).is_err());
    // 삭제된 쪽은 번호에서 빠진다
    s.pages_set_deleted(d.id, &[d.pages[0].id], true).unwrap();
    let p = s.split_plan(d.id, &SplitSpec::Single, &o).unwrap();
    assert_eq!(p.len(), 6);
    // 저장
    let dir = tmpdir();
    let res = s.split_save(d.id, &SplitSpec::EveryN { n: 2 }, dir.path(), &o, &|_, _, _| {}).unwrap();
    assert_eq!(res.len(), 3);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 3);
}

#[test]
fn split_by_max_size() {
    let mut s = Session::new();
    // 이미지 쪽(스캔)이라 쪽마다 크기가 일정하다
    let lines: Vec<Vec<&str>> = (0..6).map(|_| vec!["스캔 쪽 내용입니다"]).collect();
    let d = open(&mut s, "scan.pdf", scan_pdf(&lines));
    let one = s.build_pdf(d.id, &SaveOptions::default(), Some(&[d.pages[0].id]), &|_, _| {}).unwrap().bytes.len() as u64;
    let max = one * 5 / 2; // 2쪽은 들어가고 3쪽은 안 들어간다
    let parts = s.split_plan(d.id, &SplitSpec::MaxSize { max_bytes: max }, &SaveOptions::default()).unwrap();
    assert_eq!(parts.iter().map(|p| p.page_ids.len()).sum::<usize>(), 6);
    for p in &parts {
        let sz = s.build_pdf(d.id, &SaveOptions::default(), Some(&p.page_ids), &|_, _| {}).unwrap().bytes.len() as u64;
        assert!(sz <= max || p.page_ids.len() == 1, "{} 쪽 {sz} > {max}", p.page_ids.len());
    }
    assert!(parts.len() >= 3 && parts.len() <= 4, "{}", parts.len());
}

fn form_pdf() -> Vec<u8> {
    let ap = "<< /Type /XObject /Subtype /Form /BBox [0 0 150 30] /Resources << /Font << /Helv 7 0 R >> >> /Length 63 >>\nstream\n0 0 0 rg 0 0 150 30 re f 1 g BT /Helv 14 Tf 4 8 Td (FORMVALUE) Tj ET\nendstream";
    let objs = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [5 0 R] /DA (/Helv 0 Tf 0 g) >> >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Contents 4 0 R /Annots [5 0 R] /Resources << >> >>".to_string(),
        "<< /Length 0 >>\nstream\n\nendstream".to_string(),
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (name) /V (FORMVALUE) /Rect [20 100 170 130] /F 4 /AP << /N 6 0 R >> >>".to_string(),
        ap.to_string(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
    ];
    raw_pdf(&objs, "")
}

#[test]
fn form_flatten_removes_fields_but_keeps_look() {
    let mut s = Session::new();
    let d = open(&mut s, "form.pdf", form_pdf());
    let dir = tmpdir();
    let flat = dir.path().join("flat.pdf");
    let mut o = SaveOptions::default();
    o.flatten_forms = true;
    s.save_document(d.id, &flat, &o, None, &|_, _| {}).unwrap();
    let bytes = std::fs::read(&flat).unwrap();
    let txt = String::from_utf8_lossy(&bytes);
    assert!(!txt.contains("/AcroForm") && !txt.contains("/Widget"), "폼 필드가 남아 있음");
    // 모양은 유지: 위젯 자리(검은 막대)가 그려져 있다
    let mut s2 = Session::new();
    let d2 = open(&mut s2, "flat.pdf", bytes);
    let img = s2.render_page(d2.id, d2.pages[0].id, &modupdf_engine::render::RenderOpts { width_px: Some(300), scale: None, fmt: modupdf_engine::render::Fmt::Png, quality: 85, overlays: false }).unwrap();
    let im = image::load_from_memory(&img).unwrap().to_luma8();
    let dark = im.pixels().filter(|p| p.0[0] < 60).count();
    assert!(dark > 500, "평면화 뒤 위젯 모양이 사라짐: {dark}");
}

#[test]
fn reverse_pages_and_undo() {
    let mut s = Session::new();
    let d = open(&mut s, "a.pdf", sample());
    let ids: Vec<u64> = d.pages.iter().map(|p| p.id).collect();
    // 가운데 쪽을 삭제 표시하면 그 쪽은 제자리를 지키고 나머지만 뒤집힌다
    let d1 = s.pages_set_deleted(d.id, &[ids[1]], true).unwrap();
    assert!(d1.pages[1].deleted);
    let d2 = s.pages_reverse(d.id).unwrap();
    let after: Vec<u64> = d2.pages.iter().map(|p| p.id).collect();
    assert_eq!(after, vec![ids[2], ids[1], ids[0]]);
    assert!(d2.pages[1].deleted);
    let d3 = s.undo(d.id).unwrap();
    assert_eq!(d3.pages.iter().map(|p| p.id).collect::<Vec<_>>(), ids);
}

#[test]
fn overlays_clear_is_one_undo_step() {
    let mut s = Session::new();
    let d = open(&mut s, "a.pdf", sample());
    let pid = d.pages[0].id;
    let mk = |x: f32| Overlay::Mask { id: 0, rect: Rect::new(x, 0.1, 0.1, 0.05), color: "#000000".into(), origin: MaskOrigin::Manual };
    s.overlay_add(d.id, pid, mk(0.1)).unwrap();
    s.overlay_add(d.id, pid, mk(0.3)).unwrap();
    s.overlay_add(d.id, pid, Overlay::Check { id: 0, rect: Rect::new(0.5, 0.5, 0.04, 0.04), color: "#000000".into() }).unwrap();
    let n = s.overlays_clear(d.id, pid, true).unwrap();
    assert_eq!(n, 2);
    let st = s.state(d.id).unwrap();
    assert_eq!(st.pages[0].overlays.len(), 1);
    assert!(!st.pages[0].has_mask);
    let st = s.undo(d.id).unwrap();
    assert_eq!(st.pages[0].overlays.len(), 3);
    assert!(s.overlays_clear(d.id, d.pages[1].id, true).is_err());
}

#[test]
fn mosaic_mask_is_opaque_and_safe_saved() {
    let mut s = Session::new();
    let d = open(&mut s, "a.pdf", sample());
    let pid = d.pages[0].id;
    s.overlay_add(d.id, pid, Overlay::Mask { id: 0, rect: Rect::new(0.05, 0.05, 0.9, 0.3), color: "mosaic".into(), origin: MaskOrigin::Manual }).unwrap();
    let dir = tmpdir();
    let out = dir.path().join("mosaic.pdf");
    let res = s.save_document(d.id, &out, &SaveOptions::default(), None, &|_, _| {}).unwrap();
    assert_eq!(res.mode, "safe_image");
    let v = res.verify.unwrap();
    assert!(v.ok && v.chars_found == 0, "{v:?}");
}

#[test]
fn merge_interleave_front_back() {
    let mut s = Session::new();
    let a = open(&mut s, "front.pdf", text_pdf(&[vec!["앞1"], vec!["앞2"], vec!["앞3"]]));
    let b = open(&mut s, "back.pdf", text_pdf(&[vec!["뒤3"], vec!["뒤2"], vec!["뒤1"]]));
    let m = s.documents_merge_opts(&[a.id, b.id], "합침.pdf", true, true).unwrap();
    assert!(m.dirty && m.pages.len() == 6);
    let texts: Vec<String> = m.pages.iter().map(|p| s.page_text(m.id, p.id).unwrap().text).collect();
    let joined: Vec<&str> = texts.iter().map(|t| t.trim()).collect();
    assert_eq!(joined, vec!["앞1", "뒤1", "앞2", "뒤2", "앞3", "뒤3"]);
    assert!(s.documents_merge_opts(&[a.id], "x.pdf", true, false).is_err());
}

#[test]
fn added_text_embeds_only_used_characters() {
    let mut s = Session::new();
    let d = open(&mut s, "a.pdf", sample());
    let dir = tmpdir();
    let plain = dir.path().join("p.pdf");
    s.save_document(d.id, &plain, &SaveOptions::default(), None, &|_, _| {}).unwrap();
    for (i, bold) in [false, true].into_iter().enumerate() {
        s.overlay_add(d.id, d.pages[i].id, Overlay::Text { id: 0, rect: Rect::new(0.1, 0.5, 0.8, 0.1), text: "추가한 글자 Abc 123 뷁똠".into(), font_size_pt: 18.0, color: "#000000".into(), bold, align: Align::Left, kind: TextKind::Text }).unwrap();
    }
    let out = dir.path().join("t.pdf");
    s.save_document(d.id, &out, &SaveOptions::default(), None, &|_, _| {}).unwrap();
    let (a, b) = (std::fs::metadata(&plain).unwrap().len(), std::fs::metadata(&out).unwrap().len());
    println!("원본 저장 {a} bytes, 글자 추가 {b} bytes");
    assert!(b < a + 300_000, "글꼴 전체가 들어감: {a} -> {b}");
    let txt = extract_all(std::fs::read(&out).unwrap());
    assert_eq!(txt.matches("추가한 글자 Abc 123 뷁똠").count(), 2, "{txt:?}");
    let g = render_gray(&s, d.id, d.pages[0].id, 1.0, true);
    assert!(ink(&g, &Rect::new(0.1, 0.5, 0.4, 0.04)) > 0.05, "글자가 그려지지 않음");
}

#[test]
fn shared_font_is_not_duplicated_per_page() {
    let pages: Vec<Vec<&str>> = (0..10).map(|_| vec!["모두의 PDF 글꼴 공유 시험"]).collect();
    let src = text_pdf(&pages);
    let before = src.len() as u64;
    let mut s = Session::new();
    let d = open(&mut s, "a.pdf", src);
    // 순서를 섞어도(뒤쪽을 앞으로) 공유가 유지돼야 한다
    let last = d.pages[9].id;
    s.pages_move(d.id, &[last], Some(d.pages[0].id)).unwrap();
    let dir = tmpdir();
    let out = dir.path().join("o.pdf");
    s.save_document(d.id, &out, &SaveOptions::default(), None, &|_, _| {}).unwrap();
    let after = std::fs::metadata(&out).unwrap().len();
    println!("원본 {before} bytes -> 저장 {after} bytes");
    assert!(after < before * 3 / 2, "글꼴 중복: {before} -> {after}");
}
