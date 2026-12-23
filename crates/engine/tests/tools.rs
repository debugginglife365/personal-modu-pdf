mod common;
use common::*;
use modupdf_engine::testutil::*;
use modupdf_engine::tools::{inspect_hidden_bytes, PaperSize};
use modupdf_engine::types::*;
use modupdf_engine::*;

#[test]
fn encrypted_open_and_save_with_password() {
    if !qpdf::available() {
        eprintln!("SKIP(qpdf 없음): encrypted_open_and_save_with_password");
        return;
    }
    let mut s = Session::new();
    let src = text_pdf(&[vec!["비밀 문서 본문"]]);
    let enc = encrypted_pdf(&src, "p@ss한글").unwrap();
    let dir = tmpdir();
    let p = write_tmp(dir.path(), "enc.pdf", &enc);
    let r = s.open_documents(&[p.clone()], &Default::default());
    assert_eq!(r.failed.len(), 1);
    assert_eq!(r.failed[0].code, "PASSWORD_REQUIRED");
    let mut pw = std::collections::HashMap::new();
    pw.insert(p.display().to_string(), "틀린암호".to_string());
    assert_eq!(s.open_documents(&[p.clone()], &pw).failed[0].code, "PASSWORD_WRONG");
    pw.insert(p.display().to_string(), "p@ss한글".to_string());
    let r = s.open_documents(&[p.clone()], &pw);
    assert_eq!(r.opened.len(), 1, "{:?}", r.failed);
    assert!(r.opened[0].encrypted);
    // 암호 해제 = 열어서 새 파일로 저장(암호 없이)
    let out = dir.path().join("dec.pdf");
    s.save_document(r.opened[0].id, &out, &SaveOptions::default(), None, &|_, _| {}).unwrap();
    assert!(extract_all(std::fs::read(&out).unwrap()).contains("비밀 문서 본문"));
    // 암호 설정
    let out2 = dir.path().join("locked.pdf");
    s.save_document(r.opened[0].id, &out2, &SaveOptions { password: Some(Passwords { user: "열쇠1234".into(), owner: "owner".into() }), ..Default::default() }, None, &|_, _| {}).unwrap();
    let again = s.open_documents(&[out2.clone()], &Default::default());
    assert_eq!(again.failed[0].code, "PASSWORD_REQUIRED");
    let mut pw2 = std::collections::HashMap::new();
    pw2.insert(out2.display().to_string(), "열쇠1234".to_string());
    assert_eq!(s.open_documents(&[out2], &pw2).opened.len(), 1);
}

#[test]
fn corrupt_files_are_repaired() {
    if !qpdf::available() {
        eprintln!("SKIP(qpdf 없음): corrupt_files_are_repaired");
        return;
    }
    let pages: Vec<Vec<&str>> = (0..6).map(|_| vec!["손상 시험 쪽 본문"]).collect();
    let good = text_pdf(&pages);
    let dir = tmpdir();
    for (name, bytes, min_pages) in [("xref.pdf", broken_xref(&good), 6usize), ("trunc.pdf", truncated(&good), 1)] {
        let p = write_tmp(dir.path(), name, &bytes);
        let mut s = Session::new();
        let r = s.open_documents(&[p], &Default::default());
        assert_eq!(r.opened.len(), 1, "{name}: {:?}", r.failed);
        assert!(r.opened[0].pages.len() >= min_pages, "{name}: {}", r.opened[0].pages.len());
        // 쪽이 그려진다
        let png = s.render_page(r.opened[0].id, r.opened[0].pages[0].id, &Default::default());
        assert!(png.is_ok(), "{name}");
    }
    // PDF 머리글이 없는 파일은 NOT_PDF(문서 암호화·다른 형식), 머리글은 있으나 내용이 깨진 파일은 CORRUPT
    let p = write_tmp(dir.path(), "junk.pdf", b"this is not a pdf at all");
    let mut s = Session::new();
    let r = s.open_documents(&[p], &Default::default());
    assert_eq!(r.failed[0].code, "NOT_PDF", "{:?}", r.failed);
    let p = write_tmp(dir.path(), "broken.pdf", b"%PDF-1.4\nthis is not a pdf at all");
    let r = s.open_documents(&[p], &Default::default());
    assert_eq!(r.failed[0].code, "CORRUPT", "{:?}", r.failed);
    assert!(r.failed[0].detail.as_deref().unwrap_or("").contains("PDF 엔진 오류"));
}

#[test]
fn hidden_elements_inspect_and_strip() {
    let raw = hidden_stuff_pdf();
    let rep = inspect_hidden_bytes(raw.clone(), None).unwrap();
    assert!(rep.metadata.iter().any(|m| m.contains("Author")), "{rep:?}");
    assert_eq!(rep.attachments, 1, "{rep:?}");
    assert_eq!(rep.annotations, 1, "{rep:?}");
    assert!(rep.bookmarks >= 1, "{rep:?}");
    if qpdf::available() {
        assert!(rep.has_javascript && rep.has_open_action && rep.has_xmp_metadata, "{rep:?}");
    }
    // 일반 저장 + 숨은 요소 제거 → 모두 사라짐
    let mut s = Session::new();
    let d = open(&mut s, "h.pdf", raw);
    let dir = tmpdir();
    let out = dir.path().join("clean.pdf");
    s.save_document(d.id, &out, &SaveOptions { strip_hidden: true, ..Default::default() }, None, &|_, _| {}).unwrap();
    let bytes = std::fs::read(&out).unwrap();
    let rep2 = inspect_hidden_bytes(bytes.clone(), None).unwrap();
    assert_eq!(rep2.attachments, 0, "{rep2:?}");
    assert_eq!(rep2.annotations, 0, "{rep2:?}");
    assert_eq!(rep2.bookmarks, 0, "{rep2:?}");
    assert!(!rep2.has_javascript && !rep2.has_open_action && !rep2.has_xmp_metadata, "{rep2:?}");
    assert!(!rep2.metadata.iter().any(|m| m.contains("Author") || m.contains("Title")), "{rep2:?}");
    for needle in [&b"secret"[..], b"hello world"] {
        assert!(!bytes.windows(needle.len()).any(|w| w == needle));
    }
    // 열린 문서 기준 점검
    let r = s.inspect_hidden_doc(d.id).unwrap();
    assert_eq!(r.attachments, 1);
}

fn helvetica_pdf(text: &str) -> Vec<u8> {
    let stream = format!("BT /F1 24 Tf 72 700 Td ({text}) Tj ET");
    let objs = ["<</Type/Catalog/Pages 2 0 R>>".to_string(), "<</Type/Pages/Kids[3 0 R]/Count 1>>".into(), "<</Type/Page/Parent 2 0 R/MediaBox[0 0 595 842]/Resources<</Font<</F1 5 0 R>>>>/Contents 4 0 R>>".into(), format!("<</Length {}>>\nstream\n{stream}\nendstream", stream.len()), "<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>".into()];
    let mut b = b"%PDF-1.4\n".to_vec();
    let mut off = vec![];
    for (i, o) in objs.iter().enumerate() {
        off.push(b.len());
        b.extend(format!("{} 0 obj\n{o}\nendobj\n", i + 1).bytes());
    }
    let x = b.len();
    b.extend(b"xref\n0 6\n0000000000 65535 f \n");
    for n in off {
        b.extend(format!("{n:010} 00000 n \n").bytes());
    }
    b.extend(format!("trailer\n<</Size 6/Root 1 0 R>>\nstartxref\n{x}\n%%EOF").bytes());
    b
}

#[test]
fn compress_lossless_and_image() {
    let mut s = Session::new();
    let pages: Vec<Vec<&str>> = (0..8).map(|_| vec!["압축 시험 문장입니다 반복 반복 반복"]).collect();
    let d = open(&mut s, "c.pdf", text_pdf(&pages));
    let dir = tmpdir();
    let plain = s.save_document(d.id, &dir.path().join("a.pdf"), &SaveOptions::default(), None, &|_, _| {}).unwrap();
    if qpdf::available() {
        let lossless = s.save_document(d.id, &dir.path().join("b.pdf"), &SaveOptions { compress: Compress::Named(CompressName::Lossless), ..Default::default() }, None, &|_, _| {}).unwrap();
        assert!(lossless.bytes <= plain.bytes, "{} > {}", lossless.bytes, plain.bytes);
        assert_eq!(lossless.mode, "normal");
        assert!(extract_all(std::fs::read(dir.path().join("b.pdf")).unwrap()).contains("압축 시험"));
    } else {
        eprintln!("SKIP(qpdf 없음): lossless");
    }
    let img = s.save_document(d.id, &dir.path().join("c.pdf"), &SaveOptions { compress: Compress::Image { image_dpi: 100, jpeg_quality: 60 }, ..Default::default() }, None, &|_, _| {}).unwrap();
    // 글꼴이 통째로 든 이 문서는 그림이 더 작으므로 그림으로 저장한다
    assert_eq!(img.mode, "safe_image");
    // 글꼴을 담지 않은 글자 문서는 그림으로 바꾸면 커지므로 글자 유지 방식으로 저장한다
    let t = open(&mut s, "t.pdf", helvetica_pdf("keep this text"));
    let kept = s.save_document(t.id, &dir.path().join("e.pdf"), &SaveOptions { compress: Compress::Image { image_dpi: 100, jpeg_quality: 60 }, ..Default::default() }, None, &|_, _| {}).unwrap();
    assert_eq!(kept.mode, "normal");
    assert!(kept.warnings.iter().any(|w| w.contains("더 커져서")), "{:?}", kept.warnings);
    assert!(extract_all(std::fs::read(dir.path().join("e.pdf")).unwrap()).contains("keep this text"));
    // 사진 위주 문서는 그림으로 변환한 결과가 작아 그대로 쓴다
    let noise = image::RgbImage::from_fn(1600, 1200, |x, y| { let v = (x.wrapping_mul(2654435761) ^ y.wrapping_mul(40503)).wrapping_mul(2246822519); image::Rgb([(v >> 24) as u8, (v >> 16) as u8, (v >> 8) as u8]) });
    let p = dir.path().join("noise.png");
    noise.save(&p).unwrap();
    let ph = s.images_to_document(&[p], PaperSize::A4, 0.0, "사진.pdf").unwrap();
    let small = s.save_document(ph.id, &dir.path().join("d.pdf"), &SaveOptions { compress: Compress::Image { image_dpi: 72, jpeg_quality: 40 }, ..Default::default() }, None, &|_, _| {}).unwrap();
    assert_eq!(small.mode, "safe_image");
}

#[test]
fn images_to_document_and_back() {
    let mut s = Session::new();
    let dir = tmpdir();
    let mut paths = vec![];
    for (i, (w, h)) in [(400u32, 300u32), (300, 500)].iter().enumerate() {
        let img = image::RgbaImage::from_fn(*w, *h, |x, _| if x < w / 2 { image::Rgba([255, 0, 0, 255]) } else { image::Rgba([0, 0, 255, 128]) });
        let p = dir.path().join(format!("i{i}.png"));
        image::DynamicImage::ImageRgba8(img).save(&p).unwrap();
        paths.push(p);
    }
    let d = s.images_to_document(&paths, PaperSize::A4, 20.0, "이미지.pdf").unwrap();
    assert_eq!(d.pages.len(), 2);
    assert!((d.pages[0].w_pt - 841.89).abs() < 1.0, "가로 이미지는 가로 쪽"); // 400x300 → 가로
    assert!((d.pages[1].w_pt - 595.28).abs() < 1.0);
    let d2 = s.images_to_document(&paths, PaperSize::Fit, 0.0, "fit.pdf").unwrap();
    assert!((d2.pages[0].w_pt - 400.0 * 72.0 / 150.0).abs() < 1.0);
    // PDF → 이미지
    let out = tmpdir();
    let files = s.doc_to_images(d.id, None, out.path(), render::Fmt::Png, 100).unwrap();
    assert_eq!(files.len(), 2);
    assert!(files[0].ends_with("이미지_001.png"), "{}", files[0]);
    let im = image::open(&files[0]).unwrap();
    assert!((im.width() as f32 - 841.89 * 100.0 / 72.0).abs() < 2.0);
    // 이미지 PDF에서 투명 영역은 흰색으로 합성됨
    let g = render_gray(&s, d.id, d.pages[0].id, 1.0, false);
    assert!(g.get_pixel(g.width() - 40, g.height() / 2)[0] > 100);
}

#[test]
fn pdf_to_text_blank_detect_nup() {
    let mut s = Session::new();
    let d = open(&mut s, "t.pdf", text_pdf(&[vec!["첫 쪽 본문 내용입니다", "둘째 줄"], vec![], vec!["셋째 쪽 본문"]]));
    let (txt, none) = s.doc_to_text(d.id, None).unwrap();
    assert!(txt.contains("첫 쪽 본문 내용입니다") && txt.contains("셋째 쪽 본문"));
    assert_eq!(none, 1);
    // 빈 쪽 감지: 글자 없는 2쪽만
    let blanks = s.blank_detect(d.id, 0.0004).unwrap();
    assert_eq!(blanks, vec![d.pages[1].id]);
    // 삽입한 빈 쪽도 감지
    let (st, ids) = s.pages_insert_blank(d.id, None, 1, session::BlankSize::A4, None).unwrap();
    let blanks = s.blank_detect(st.id, 0.0004).unwrap();
    assert!(blanks.contains(&ids[0]) && blanks.len() == 2);
    // 스캔(그림) 문서에서도 구분
    let sc = open(&mut s, "scan.pdf", scan_pdf(&[vec!["스캔 본문 글자"], vec![]]));
    assert_eq!(s.blank_detect(sc.id, 0.0004).unwrap(), vec![sc.pages[1].id]);
    // 모아찍기: 4쪽 → 2x2 한 장
    let four = open(&mut s, "f.pdf", text_pdf(&[vec!["가"], vec!["나"], vec!["다"], vec!["라"], vec!["마"]]));
    let n = s.nup_document(four.id, None, 2, 2, PaperSize::A4, true, "모아찍기.pdf").unwrap();
    assert_eq!(n.pages.len(), 2);
    assert!(n.pages[0].w_pt > n.pages[0].h_pt, "가로 방향");
    let t = s.page_text(n.id, n.pages[0].id).unwrap();
    assert!(t.text.contains('가') && t.text.contains('라'), "{:?}", t.text);
}

#[test]
fn toc_maps_to_page_ids() {
    let mut s = Session::new();
    let d = open(&mut s, "h.pdf", hidden_stuff_pdf());
    let toc = s.get_toc(d.id).unwrap();
    assert_eq!(toc.len(), 1, "{toc:?}");
    assert_eq!(toc[0].title, "장 제목");
    assert_eq!(toc[0].page_id, Some(d.pages[0].id));
    // 삭제한 쪽을 가리키는 항목은 연결이 끊긴다
    s.pages_set_deleted(d.id, &[d.pages[0].id], true).unwrap();
    assert_eq!(s.get_toc(d.id).unwrap()[0].page_id, None);
}

#[test]
fn render_limits_and_formats() {
    let mut s = Session::new();
    let d = open(&mut s, "a.pdf", text_pdf(&[vec!["렌더"]]));
    let pid = d.pages[0].id;
    let e = s.render_page(d.id, pid, &render::RenderOpts { scale: Some(40.0), ..Default::default() }).unwrap_err();
    assert_eq!(e.code, "TOO_LARGE");
    let jpg = s.render_page(d.id, pid, &render::RenderOpts { width_px: Some(300), scale: None, fmt: render::Fmt::Jpg, quality: 80, overlays: false }).unwrap();
    assert!(jpg.starts_with(&[0xFF, 0xD8]));
    assert_eq!(image::load_from_memory(&jpg).unwrap().width(), 300);
    // 썸네일은 캐시되고, 편집하면 무효화된다
    let a = s.render_thumb(d.id, pid, 120).unwrap();
    let b = s.render_thumb(d.id, pid, 120).unwrap();
    assert!(std::sync::Arc::ptr_eq(&a, &b));
    s.pages_rotate(d.id, &[pid], 90).unwrap();
    let c = s.render_thumb(d.id, pid, 120).unwrap();
    assert!(!std::sync::Arc::ptr_eq(&a, &c));
    assert_eq!(image::load_from_memory(&c).unwrap().width(), 120);
}

#[test]
fn image_prepare_removes_white_background() {
    let mut s = Session::new();
    let mut im = image::RgbaImage::from_pixel(60, 40, image::Rgba([255, 255, 255, 255]));
    for x in 20..40 {
        for y in 10..30 {
            im.put_pixel(x, y, image::Rgba([10, 10, 80, 255]));
        }
    }
    let info = s.image_store(im).unwrap();
    let p = s.image_prepare(info.image_id, true, 235, true).unwrap();
    assert_eq!((p.w_px, p.h_px), (20, 20));
    let out = s.image_rgba(p.image_id).unwrap();
    assert_eq!(out.get_pixel(5, 5)[3], 255);
}
