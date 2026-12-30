//! Linux 시스템 클립보드(GTK). GTK는 화면 스레드에서만 부를 수 있다.
//! 세션 잠금을 쥔 채 부르지 않는다(화면 스레드의 쪽 그리기가 같은 잠금을 기다려 서로 멈출 수 있다).
use gtk::gdk;
use modupdf_engine::error::{Error, Result};
use tauri::AppHandle;

const PAGES: &str = "application/x-modupdf-pages";

fn on_main<T: Send + 'static>(app: &AppHandle, work: impl FnOnce(&gtk::Clipboard) -> T + Send + 'static) -> Result<T> {
    let (tx, rx) = std::sync::mpsc::channel();
    app.run_on_main_thread(move || {
        let _ = tx.send(work(&gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD)));
    })
    .map_err(|e| Error::internal(format!("클립보드를 열지 못했습니다: {e}")))?;
    rx.recv_timeout(std::time::Duration::from_secs(10)).map_err(|_| Error::internal("클립보드가 응답하지 않습니다"))
}

pub fn write_pages(app: &AppHandle, payload: Vec<u8>) -> bool {
    on_main(app, move |c| {
        c.set_with_data(&[gtk::TargetEntry::new(PAGES, gtk::TargetFlags::empty(), 0)], move |_, data, _| data.set(&gdk::Atom::intern(PAGES), 8, &payload))
    })
    .unwrap_or(false)
}

/// 지금 클립보드에 우리 쪽 형식이 없으면 None(다른 것을 복사한 뒤)
pub fn read_pages(app: &AppHandle) -> Option<Vec<u8>> {
    on_main(app, |c| {
        let atom = gdk::Atom::intern(PAGES);
        // 어떤 프로그램은 없는 형식을 요청해도 글자를 돌려준다. 형식 목록과 내용(표식 4바이트 뒤의 PDF)을 모두 확인한다
        if !c.wait_is_target_available(&atom) {
            return None;
        }
        c.wait_for_contents(&atom).map(|s| s.data()).filter(|d| d.get(4..).is_some_and(|p| p.starts_with(b"%PDF")))
    })
    .ok()
    .flatten()
}

/// 클립보드의 그림(RGBA). 없으면 None
pub fn read_image(app: &AppHandle) -> Option<image::RgbaImage> {
    let (w, h, stride, channels, bytes) = on_main(app, |c| {
        c.wait_for_image().map(|p| (p.width() as usize, p.height() as usize, p.rowstride() as usize, p.n_channels() as usize, p.read_pixel_bytes().to_vec()))
    })
    .ok()
    .flatten()?;
    let mut out = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            let px = bytes.get(y * stride + x * channels..y * stride + x * channels + channels)?;
            out.extend_from_slice(&[px[0], px[1], px[2], if channels == 4 { px[3] } else { 255 }]);
        }
    }
    image::RgbaImage::from_raw(w as u32, h as u32, out)
}
