//! 기술 시험: PC판 엔진이 안드로이드에서 도는지 확인한다(출시 코드 아님).
use modupdf_engine::{qpdf, render::{Fmt, RenderOpts}, Session};
use std::path::Path;

pub struct SpikeReport {
    pub png: Vec<u8>,
    pub lines: Vec<String>,
}

pub fn run_spike(pdf_path: String, work_dir: String, qpdf_path: String) -> SpikeReport {
    let mut lines = vec![];
    let mut png = vec![];
    std::env::set_var("MODUPDF_QPDF", &qpdf_path);
    let mut s = Session::new();
    match s.open_path(Path::new(&pdf_path), None) {
        Ok((doc, _)) => {
            lines.push(format!("열기 통과: {}쪽", doc.pages.len()));
            let page = doc.pages[0].id;
            let t = std::time::Instant::now();
            let opts = RenderOpts { width_px: Some(1080), scale: None, fmt: Fmt::Png, quality: 90, overlays: false };
            match s.render_page(doc.id, page, &opts) {
                Ok(b) => { lines.push(format!("그리기 통과: {}ms", t.elapsed().as_millis())); png = b; }
                Err(e) => lines.push(format!("그리기 실패: {} {:?}", e.message, e.detail)),
            }
            match s.page_text(doc.id, page) {
                Ok(p) => lines.push(format!("글자 읽기: {}", p.text.replace('\n', " ").chars().take(80).collect::<String>())),
                Err(e) => lines.push(format!("글자 읽기 실패: {}", e.message)),
            }
        }
        Err(e) => lines.push(format!("열기 실패: {} {:?}", e.message, e.detail)),
    }
    match qpdf::run_version(Path::new(&qpdf_path)) {
        Ok(v) => lines.push(format!("qpdf 실행 통과: {v}")),
        Err(e) => lines.push(format!("qpdf 실행 실패: {e}")),
    }
    let enc = Path::new(&work_dir).join("enc.pdf");
    match qpdf::encrypt(Path::new(&pdf_path), &enc, "1234", "") {
        Ok(()) => {
            let mut s2 = Session::new();
            let locked = s2.open_path(&enc, None).is_err();
            let opened = s2.open_path(&enc, Some("1234")).is_ok();
            lines.push(format!("암호: 암호 없이 거부 {locked}, 암호로 열기 {opened}"));
        }
        Err(e) => lines.push(format!("암호 설정 실패: {} {:?}", e.message, e.detail)),
    }
    SpikeReport { png, lines }
}
