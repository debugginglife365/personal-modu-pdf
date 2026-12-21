//! Python 보조 읽기 시험.
mod common;
use modupdf_engine::diag;
use modupdf_engine::*;
use std::collections::HashMap;
use std::path::PathBuf;

fn find_python() -> Option<PathBuf> {
    let names: &[&str] = if cfg!(windows) { &["python.exe", "python3.exe"] } else { &["python3", "python"] };
    std::env::var_os("PATH").and_then(|p| std::env::split_paths(&p).find_map(|d| names.iter().map(|n| d.join(n)).find(|f| f.is_file() && !f.to_string_lossy().contains("WindowsApps"))))
}
fn tmp(name: &str) -> PathBuf { let d = std::env::temp_dir().join(format!("modupdf-compat-{}", std::process::id())); std::fs::create_dir_all(&d).unwrap(); d.join(name) }

#[test]
fn helper_reads_allowed_bytes_without_calling_it_drm_support() {
    let Some(py) = find_python() else { eprintln!("Python 없음: 건너뜀"); return; };
    let drm = tmp("drm.pdf"); std::fs::write(&drm, b"<protected bytes>").unwrap();
    let real = tmp("real.pdf"); std::fs::write(&real, diag::tiny_pdf()).unwrap();
    let script = tmp("reader.py");
    std::fs::write(&script, format!("import sys\nsys.stdout.buffer.write(open(r'{}','rb').read())\n", real.display())).unwrap();
    std::env::set_var("MODUPDF_PYTHON", &py); std::env::set_var("MODUPDF_PYREAD", &script);
    let mut s = Session::new();
    let r = s.open_documents(&[drm], &HashMap::new());
    assert!(r.failed.is_empty(), "{:?}", r.failed); assert_eq!(r.opened.len(), 1);
    assert!(s.last_open_compat); assert!(r.warnings.iter().any(|w| w.message.contains("Python 보조 읽기")));
}
