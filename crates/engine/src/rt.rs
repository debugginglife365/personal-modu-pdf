//! PDFium 동적 로딩. 프로세스당 한 번만 로드하고 `'static`으로 둔다.
use crate::error::{Error, Result};
use pdfium_render::prelude::*;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

static PDFIUM: OnceLock<std::result::Result<&'static Pdfium, String>> = OnceLock::new();
static EXTRA_DIRS: OnceLock<Vec<PathBuf>> = OnceLock::new();
static LOADED: OnceLock<String> = OnceLock::new();

/// 실제로 불러온 pdfium 파일 경로(환경 점검용)
pub fn loaded_path() -> Option<String> {
    LOADED.get().cloned()
}

/// 앱 시작 때 리소스 폴더 등 추가 탐색 위치를 알려 준다(선택).
pub fn set_search_dirs(dirs: Vec<PathBuf>) {
    let _ = EXTRA_DIRS.set(dirs);
}

fn lib_file() -> &'static str {
    if cfg!(windows) {
        "pdfium.dll"
    } else if cfg!(target_os = "macos") {
        "libpdfium.dylib"
    } else {
        "libpdfium.so"
    }
}

pub fn candidate_dirs() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = vec![];
    if let Ok(p) = std::env::var("MODUPDF_PDFIUM") {
        let p = PathBuf::from(p);
        v.push(if p.is_file() { p.parent().map(Path::to_path_buf).unwrap_or(p) } else { p });
    }
    if let Some(d) = EXTRA_DIRS.get() {
        v.extend(d.iter().cloned());
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(d) = exe.parent() {
            v.push(d.to_path_buf());
            v.push(d.join("resources"));
            v.push(d.join("resources").join("pdfium"));
            v.push(d.join("pdfium"));
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        v.push(PathBuf::from(home).join(".cache/modupdf/pdfium/lib"));
    }
    v.push(PathBuf::from("resources/pdfium"));
    v
}

fn load() -> std::result::Result<&'static Pdfium, String> {
    for d in candidate_dirs() {
        let f = d.join(lib_file());
        if f.is_file() {
            return match Pdfium::bind_to_library(&f) {
                Ok(b) => {
                    let _ = LOADED.set(f.display().to_string());
                    Ok(Box::leak(Box::new(Pdfium::new(b))))
                }
                Err(e) => Err(format!("{}: {e:?}", f.display())),
            };
        }
    }
    match Pdfium::bind_to_system_library() {
        Ok(b) => Ok(Box::leak(Box::new(Pdfium::new(b)))),
        Err(e) => Err(format!("{} 를 찾지 못했습니다 ({e:?})", lib_file())),
    }
}

pub fn pdfium() -> Result<&'static Pdfium> {
    match PDFIUM.get_or_init(load) {
        Ok(p) => Ok(*p),
        Err(m) => Err(Error::new("PDFIUM_MISSING", "PDF 엔진(pdfium)을 불러오지 못했습니다. 설치가 손상되었을 수 있습니다.").with_detail(m.clone())),
    }
}

pub fn pdfium_version() -> String {
    match pdfium() {
        Ok(_) => "loaded".to_string(),
        Err(_) => "missing".to_string(),
    }
}
