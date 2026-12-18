//! 호환 읽기(python.exe) 시험. 환경 변수를 쓰므로 이 파일에는 시험을 하나만 둔다.
mod common;
use modupdf_engine::diag;
use modupdf_engine::*;
use std::collections::HashMap;
use std::path::PathBuf;

/// PATH에서 Python 실행 파일을 찾는다(Windows 빌드 VM에는 없을 수 있다).
fn find_python() -> Option<PathBuf> {
    let names: &[&str] = if cfg!(windows) { &["python.exe", "python3.exe"] } else { &["python3", "python"] };
    std::env::var_os("PATH").and_then(|p| {
        std::env::split_paths(&p).find_map(|d| names.iter().map(|n| d.join(n)).find(|f| f.is_file() && !f.to_string_lossy().contains("WindowsApps")))
    })
}

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("modupdf-compat-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d.join(name)
}

#[test]
fn compat_reader_opens_drm_file_and_explains_failures() {
    let Some(py) = find_python() else {
        eprintln!("Python이 없어 호환 읽기 시험을 건너뜁니다(앱의 환경 점검이 동봉 python.exe를 직접 확인한다)");
        return;
    };
    // 직접 읽으면 DRM 머리글만 보이는 파일(진짜 DRM 대신 흉내)
    let drm = tmp("drm.pdf");
    let mut b = b"<NASCA DRM File>\x00\x01".to_vec();
    b.extend(std::iter::repeat(0xA7u8).take(4000));
    std::fs::write(&drm, &b).unwrap();
    // 허용된 프로세스가 받는 복호화 내용 흉내: 읽기 스크립트가 진짜 PDF를 내보낸다
    let real = tmp("real.pdf");
    std::fs::write(&real, diag::tiny_pdf()).unwrap();
    let ok_script = tmp("ok.py");
    std::fs::write(&ok_script, format!("import sys\nsys.stdout.buffer.write(open(r'{}','rb').read())\n", real.display())).unwrap();
    let bad_script = tmp("bad.py");
    std::fs::write(&bad_script, "import sys\nsys.stderr.write('PermissionError: denied\\n')\nsys.exit(3)\n").unwrap();
    let plain_script = tmp("plain.py");
    std::fs::write(&plain_script, "import sys\nsys.stdout.buffer.write(b'<NASCA DRM File>still encrypted')\n").unwrap();

    // 1) 성공: 호환 읽기로 열리고 경고가 붙는다
    std::env::set_var("MODUPDF_PYTHON", &py);
    std::env::set_var("MODUPDF_PYREAD", &ok_script);
    let mut s = Session::new();
    let r = s.open_documents(&[drm.clone()], &HashMap::new());
    assert!(r.failed.is_empty(), "{:?}", r.failed.iter().map(|f| (&f.code, &f.detail)).collect::<Vec<_>>());
    assert_eq!(r.opened.len(), 1);
    assert_eq!(r.opened[0].pages.len(), 1);
    assert!(r.warnings.iter().any(|w| w.message.contains("호환 읽기")), "{:?}", r.warnings.len());

    // 2) python이 실패: NOT_PDF 설명에 이유가 들어간다
    std::env::set_var("MODUPDF_PYREAD", &bad_script);
    let mut s = Session::new();
    let e = s.open_path(&drm, None).unwrap_err();
    assert_eq!(e.code, "NOT_PDF");
    assert!(e.message.contains("NASCA"), "{}", e.message);
    let d = e.detail.unwrap();
    assert!(d.contains("호환 읽기를 쓰지 못했습니다") && d.contains("PermissionError"), "{d}");

    // 3) python도 암호화된 내용을 받음: 그 사실을 알려 준다
    std::env::set_var("MODUPDF_PYREAD", &plain_script);
    let mut s = Session::new();
    let e = s.open_path(&drm, None).unwrap_err();
    assert!(e.detail.unwrap().contains("호환 읽기(python.exe)로도 PDF가 아니었습니다"));

    // 4) python이 없음
    std::env::set_var("MODUPDF_PYTHON", "/nonexistent/python");
    let mut s = Session::new();
    let e = s.open_path(&drm, None).unwrap_err();
    assert!(e.detail.unwrap().contains("설치돼 있지 않습니다"));

    // 5) 정상 PDF는 호환 읽기를 쓰지 않는다
    std::env::set_var("MODUPDF_PYTHON", &py);
    std::env::set_var("MODUPDF_PYREAD", &bad_script);
    let mut s = Session::new();
    s.open_path(&real, None).unwrap();
    assert!(!s.last_open_compat);
}
