//! 글꼴 찾기와 글자 폭 측정(줄바꿈용). 글자를 PDF에 넣을 때 쓴다.
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

pub struct FontFile {
    pub bytes: Arc<Vec<u8>>,
    pub font: fontdue::Font,
    pub path: PathBuf,
}

fn dirs() -> Vec<PathBuf> {
    let mut v = vec![];
    if let Ok(p) = std::env::var("MODUPDF_FONT_DIR") {
        v.push(PathBuf::from(p));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(d) = exe.parent() {
            v.push(d.join("fonts"));
            v.push(d.join("resources").join("fonts"));
        }
    }
    if cfg!(windows) {
        let w = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
        v.push(PathBuf::from(w).join("Fonts"));
    } else {
        v.push(PathBuf::from("/usr/share/fonts/truetype/nanum"));
        v.push(PathBuf::from("/usr/share/fonts/truetype/noto"));
        v.push(PathBuf::from("/usr/share/fonts"));
    }
    v
}

fn names(bold: bool) -> &'static [&'static str] {
    if bold {
        &["malgunbd.ttf", "NanumGothicBold.ttf", "NanumBarunGothicBold.ttf", "NotoSansKR-Bold.ttf"]
    } else {
        &["malgun.ttf", "NanumGothic.ttf", "NanumBarunGothic.ttf", "NotoSansKR-Regular.ttf", "NotoSansKR.ttf"]
    }
}

fn load(bold: bool) -> Option<FontFile> {
    for d in dirs() {
        for n in names(bold) {
            let f = d.join(n);
            if let Ok(bytes) = std::fs::read(&f) {
                if let Ok(font) = fontdue::Font::from_bytes(bytes.as_slice(), fontdue::FontSettings::default()) {
                    return Some(FontFile { bytes: Arc::new(bytes), font, path: f });
                }
            }
        }
    }
    None
}

static REG: OnceLock<Option<FontFile>> = OnceLock::new();
static BOLD: OnceLock<Option<FontFile>> = OnceLock::new();

/// 한글을 낼 수 있는 글꼴. Windows는 맑은 고딕. 없으면 None(영문 기본 글꼴만 가능).
pub fn korean(bold: bool) -> Option<&'static FontFile> {
    let r = if bold { BOLD.get_or_init(|| load(true)) } else { REG.get_or_init(|| load(false)) };
    match r {
        Some(f) => Some(f),
        None if bold => korean(false),
        None => None,
    }
}

/// 글자 폭(pt). 글꼴이 없으면 글자 수 * 0.55 * 크기로 근사.
pub fn text_width(text: &str, size: f32, bold: bool) -> f32 {
    match korean(bold) {
        Some(f) => text.chars().map(|c| f.font.metrics(c, size).advance_width).sum(),
        None => text.chars().map(|c| if c.is_ascii() { 0.55 } else { 1.0 } * size).sum(),
    }
}

/// 상자 폭에 맞춰 줄바꿈(\n 존중, 글자 단위).
pub fn wrap(text: &str, size: f32, bold: bool, max_w: f32) -> Vec<String> {
    let mut lines = vec![];
    for para in text.split('\n') {
        let mut cur = String::new();
        let mut w = 0.0;
        for c in para.chars() {
            let cw = text_width(&c.to_string(), size, bold);
            if w + cw > max_w && !cur.is_empty() {
                lines.push(std::mem::take(&mut cur));
                w = 0.0;
            }
            cur.push(c);
            w += cw;
        }
        lines.push(cur);
    }
    lines
}
