//! 호환 열기(pypdf): PDF 엔진(PDFium)과 복구 도구(qpdf)가 모두 열지 못한 PDF를 마지막으로 pypdf로 다시 써 본다.
//!
//! 왜 Python을 하위 프로세스로 부르나: 일부 스캐너·복합기 PDF는 파서 호환성 문제로 엄격한 파서가 열지 못한다
//! (용량 문제가 아님). 회사에서 같은 파일을 이미 pypdf로 문제없이 처리해 왔으므로, 다른 라이브러리를 찾는 대신
//! 검증된 pypdf를 그대로 쓴다(다른 사내 PDF 분할 도구에서 쓰는 방식과 같다).
//!
//! 이 모듈은 앱이 이미 읽은 바이트를 임시 파일로 넘긴다. 원본 경로는 Python에 넘기지 않는다.
//! 동봉: 설치 폴더 `python\`(공식 embeddable 배포판 + pypdf 휠 압축 해제 + pdf_rewrite.py).
use crate::error::Error;
use crate::qpdf::TempFile;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

static EXTRA: OnceLock<Vec<PathBuf>> = OnceLock::new();
pub fn set_search_dirs(d: Vec<PathBuf>) {
    let _ = EXTRA.set(d);
}

const SCRIPT: &str = "pdf_rewrite.py";
const TIMEOUT: Duration = Duration::from_secs(180);

fn exe_name() -> &'static str {
    if cfg!(windows) {
        "python.exe"
    } else {
        "python3"
    }
}

/// (python 실행 파일, pdf_rewrite.py). 시험·개발용으로 MODUPDF_PYTHON / MODUPDF_PYREWRITE 환경 변수를 쓸 수 있다.
pub fn find() -> Option<(PathBuf, PathBuf)> {
    if let (Ok(p), Ok(s)) = (std::env::var("MODUPDF_PYTHON"), std::env::var("MODUPDF_PYREWRITE")) {
        let (p, s) = (PathBuf::from(p), PathBuf::from(s));
        if p.is_file() && s.is_file() {
            return Some((p, s));
        }
    }
    let mut dirs: Vec<PathBuf> = vec![];
    if let Some(d) = EXTRA.get() {
        dirs.extend(d.iter().cloned());
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(d) = exe.parent() {
            dirs.push(d.join("python"));
            dirs.push(d.join("resources").join("python"));
        }
    }
    dirs.into_iter().map(|d| (d.join(exe_name()), d.join(SCRIPT))).find(|(p, s)| p.is_file() && s.is_file())
}

/// 빌드한 판. `MODUPDF_EDITION=lite` 로 빌드하면 가벼운판(pypdf·Python 미포함), 그 밖에는 표준판.
pub fn lite_edition() -> bool {
    matches!(option_env!("MODUPDF_EDITION"), Some("lite"))
}

pub fn available() -> bool {
    cfg!(target_os = "macos") || find().is_some()
}

/// 스크립트를 실행하고 마지막 JSON 줄을 돌려준다.
fn run(args: &[&std::ffi::OsStr], stdin_line: &str) -> std::result::Result<serde_json::Value, String> {
    let (py, script) = find().ok_or_else(|| "호환 열기용 python.exe가 설치돼 있지 않습니다".to_string())?;
    let mut cmd = Command::new(&py);
    // -I: 사용자 환경 변수·사용자 site-packages·현재 폴더를 무시하고 동봉된 것만 쓴다
    cmd.arg("-I").arg(&script).args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = cmd.spawn().map_err(|e| format!("python.exe를 실행하지 못했습니다(보안 프로그램이 막았을 수 있습니다): {e}"))?;
    if let Some(mut si) = child.stdin.take() {
        let _ = si.write_all(stdin_line.as_bytes());
        let _ = si.write_all(b"\n");
    }
    let mut out = child.stdout.take().ok_or("표준 출력을 열지 못했습니다")?;
    let mut err = child.stderr.take().ok_or("표준 오류를 열지 못했습니다")?;
    let t_out = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = out.by_ref().take(1 << 20).read_to_string(&mut s);
        s
    });
    let t_err = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = err.by_ref().take(8192).read_to_string(&mut s);
        s
    });
    let t0 = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if t0.elapsed() > TIMEOUT => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("호환 열기가 시간 안에 끝나지 않았습니다".into());
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(e) => return Err(format!("python.exe 상태를 확인하지 못했습니다: {e}")),
        }
    }
    let stdout = t_out.join().unwrap_or_default();
    let stderr = t_err.join().unwrap_or_default();
    let last = stdout.lines().rev().find(|l| l.trim_start().starts_with('{'));
    match last.and_then(|l| serde_json::from_str::<serde_json::Value>(l).ok()) {
        Some(v) => Ok(v),
        None => Err(format!("python.exe 결과를 읽지 못했습니다: {}", stderr.lines().rev().take(3).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join(" / "))),
    }
}

fn fail_text(v: &serde_json::Value) -> String {
    let t = v.get("error_type").and_then(|s| s.as_str()).unwrap_or("Error");
    let m = v.get("message").and_then(|s| s.as_str()).unwrap_or("");
    format!("{t}: {m}")
}

/// 동봉 pypdf 버전(환경 점검용). 예: "pypdf 6.21.2 / Python 3.12.7"
pub fn version() -> std::result::Result<String, String> {
    let v = run(&[std::ffi::OsStr::new("--version")], "")?;
    if v.get("ok").and_then(|b| b.as_bool()) == Some(true) {
        Ok(format!("pypdf {} / Python {}", v["pypdf"].as_str().unwrap_or("?"), v["python"].as_str().unwrap_or("?")))
    } else {
        Err(fail_text(&v))
    }
}

/// PDF 바이트를 pypdf로 읽어 새로 쓴 바이트를 돌려준다. 실패하면 사람이 읽을 이유를 돌려준다.
pub fn rewrite(bytes: &[u8], password: Option<&str>) -> std::result::Result<Vec<u8>, String> {
    // Mac은 Python 대신 시스템의 PDFKit으로 다시 쓴다
    #[cfg(target_os = "macos")]
    return crate::macos::pdfkit_rewrite(bytes, password);
    #[allow(unreachable_code)]
    {
    let tin = TempFile::new("pyin");
    let tout = TempFile::new("pyout");
    tin.write(bytes).map_err(|e: Error| format!("임시 파일을 쓰지 못함: {}", e.message))?;
    let v = run(&[tin.path().as_os_str(), tout.path().as_os_str()], password.unwrap_or(""))?;
    if v.get("ok").and_then(|b| b.as_bool()) != Some(true) {
        return Err(fail_text(&v));
    }
    tout.read().map_err(|e| format!("결과 파일을 읽지 못함: {}", e.message))
    }
}

