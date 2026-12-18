//! 시험용 합성 PDF 생성기(앱에는 쓰이지 않음). 실제 문서·고객 자료는 쓰지 않는다.
use crate::imagepdf::{write_image_pdf, ImgPage};
use crate::rt::pdfium;
use pdfium_render::prelude::*;

/// 한글 글꼴이 들어 있는 문서. pages[i] = 그 쪽의 줄들. 각 줄은 (줄 번호 * 28 + 80)pt 아래에 쓴다.
pub fn text_pdf(pages: &[Vec<&str>]) -> Vec<u8> {
    text_pdf_sized(pages, 595.0, 842.0)
}

pub fn text_pdf_sized(pages: &[Vec<&str>], w: f32, h: f32) -> Vec<u8> {
    let font = crate::fonts::korean(false).expect("시험용 한글 글꼴이 필요합니다(NanumGothic 등)");
    let mut doc = pdfium().unwrap().create_new_pdf().unwrap();
    let tok = doc.fonts_mut().load_true_type_from_bytes(&font.bytes, true).unwrap();
    for (pi, lines) in pages.iter().enumerate() {
        let mut page = doc.pages_mut().create_page_at_end(PdfPagePaperSize::Custom(PdfPoints::new(w), PdfPoints::new(h))).unwrap();
        for (li, line) in lines.iter().enumerate() {
            let y = h - 80.0 - li as f32 * 28.0;
            if line.is_empty() {
                continue;
            }
            let obj = PdfPageTextObject::new(&doc, *line, tok, PdfPoints::new(16.0)).unwrap();
            let mut obj = obj;
            obj.translate(PdfPoints::new(60.0), PdfPoints::new(y)).unwrap();
            page.objects_mut().add_text_object(obj).unwrap();
        }
        let _ = pi;
    }
    doc.save_to_bytes().unwrap()
}

/// 글자층 없이 그림으로만 된 스캔 문서(위 text_pdf를 그림으로 렌더링한 것)
pub fn scan_pdf(pages: &[Vec<&str>]) -> Vec<u8> {
    let src = text_pdf(pages);
    let pdf = pdfium().unwrap();
    let doc = pdf.load_pdf_from_byte_vec(src, None).unwrap();
    let mut out = vec![];
    for i in 0..doc.pages().len() {
        let pg = doc.pages().get(i).unwrap();
        let bmp = pg.render_with_config(&PdfRenderConfig::new().set_target_size(1190, 1684).set_clear_color(PdfColor::WHITE)).unwrap();
        let img = bmp.as_image().unwrap();
        let mut jpg = vec![];
        let rgb = image::DynamicImage::ImageRgb8(img.to_rgb8());
        rgb.write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 85)).unwrap();
        out.push(ImgPage { jpeg: jpg, w_px: 1190, h_px: 1684, gray: false, w_pt: 595.0, h_pt: 842.0, words: vec![], place: None });
    }
    write_image_pdf(&out)
}

/// 쪽마다 /Rotate를 준 문서
pub fn rotated_pdf(pages: &[Vec<&str>], rotations: &[u16]) -> Vec<u8> {
    let src = text_pdf(pages);
    let pdf = pdfium().unwrap();
    let mut doc = pdf.load_pdf_from_byte_vec(src, None).unwrap();
    for (i, r) in rotations.iter().enumerate() {
        let mut p = doc.pages().get(i as i32).unwrap();
        p.set_rotation(match r {
            90 => PdfPageRenderRotation::Degrees90,
            180 => PdfPageRenderRotation::Degrees180,
            270 => PdfPageRenderRotation::Degrees270,
            _ => PdfPageRenderRotation::None,
        });
    }
    let _ = &mut doc;
    doc.save_to_bytes().unwrap()
}

pub fn encrypted_pdf(src: &[u8], user: &str) -> Option<Vec<u8>> {
    if !crate::qpdf::available() {
        return None;
    }
    let a = crate::qpdf::TempFile::new("t-in");
    let b = crate::qpdf::TempFile::new("t-out");
    a.write(src).ok()?;
    crate::qpdf::encrypt(a.path(), b.path(), user, "owner-pw").ok()?;
    b.read().ok()
}

pub fn truncated(src: &[u8]) -> Vec<u8> {
    src[..src.len().saturating_sub(300)].to_vec()
}

/// xref 표를 깨뜨린 것(startxref 위치를 틀리게)
pub fn broken_xref(src: &[u8]) -> Vec<u8> {
    let s = src.to_vec();
    let pat = b"startxref";
    if let Some(i) = s.windows(pat.len()).rposition(|w| w == pat) {
        let mut out = s[..i].to_vec();
        out.extend_from_slice(b"startxref\n7\n%%EOF\n");
        return out;
    }
    s
}

pub fn write_tmp(dir: &std::path::Path, name: &str, bytes: &[u8]) -> std::path::PathBuf {
    let p = dir.join(name);
    std::fs::write(&p, bytes).unwrap();
    p
}

/// 객체 본문 목록으로 최소 PDF를 만든다(xref 자동 계산). 1번 객체가 Catalog여야 한다.
pub fn raw_pdf(objs: &[String], trailer_extra: &str) -> Vec<u8> {
    let mut b = b"%PDF-1.7\n".to_vec();
    let mut offs = vec![];
    for (i, o) in objs.iter().enumerate() {
        offs.push(b.len());
        b.extend_from_slice(format!("{} 0 obj\n{}\nendobj\n", i + 1, o).as_bytes());
    }
    let x = b.len();
    b.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
    for o in offs {
        b.extend_from_slice(format!("{:010} 00000 n \n", o).as_bytes());
    }
    b.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R {} >>\nstartxref\n{}\n%%EOF\n", objs.len() + 1, trailer_extra, x).as_bytes());
    b
}

/// 메타데이터·첨부·주석·스크립트·북마크·XMP가 모두 들어 있는 문서(숨은 요소 시험용)
pub fn hidden_stuff_pdf() -> Vec<u8> {
    let objs = vec![
        "<< /Type /Catalog /Pages 2 0 R /OpenAction 6 0 R /Names << /EmbeddedFiles << /Names [(secret.txt) 8 0 R] >> >> /Outlines 10 0 R /Metadata 12 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Contents 4 0 R /Annots [5 0 R] /Resources << >> >>".to_string(),
        "<< /Length 0 >>\nstream\n\nendstream".to_string(),
        "<< /Type /Annot /Subtype /Link /Rect [10 10 100 40] /Border [0 0 0] /A << /S /JavaScript /JS (app.alert\\('x'\\)) >> >>".to_string(),
        "<< /S /JavaScript /JS (app.alert\\('hi'\\)) >>".to_string(),
        "<< /Title (Secret Title) /Author <FEFFD64DAE38B3D9> /Producer (secret-tool) >>".to_string(),
        "<< /Type /Filespec /F (secret.txt) /EF << /F 9 0 R >> >>".to_string(),
        "<< /Type /EmbeddedFile /Length 11 >>\nstream\nhello world\nendstream".to_string(),
        "<< /Type /Outlines /First 11 0 R /Last 11 0 R /Count 1 >>".to_string(),
        "<< /Title <FEFFC7A50020C81CBAA9> /Parent 10 0 R /Dest [3 0 R /Fit] >>".to_string(),
        "<< /Type /Metadata /Subtype /XML /Length 60 >>\nstream\n<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf/></x:xmpmeta>   \nendstream".to_string(),
    ];
    raw_pdf(&objs, "/Info 7 0 R")
}
