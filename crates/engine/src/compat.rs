//! Python 보조 읽기: 동봉한 Python 프로세스로 파일 내용을 읽는다.
//! DRM을 해제하거나 우회하지 않으며, 보안 제품이 허용된 프로세스에 복호화된
//! 내용을 제공하는 경우에만 결과적으로 PDF를 읽을 수 있다.
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

static EXTRA: OnceLock<Vec<PathBuf>> = OnceLock::new();
pub fn set_search_dirs(d: Vec<PathBuf>) { let _ = EXTRA.set(d); }

fn exe_name() -> &'static str { if cfg!(windows) { "python.exe" } else { "python3" } }

pub fn find() -> Option<(PathBuf, PathBuf)> {
    if let (Ok(p), Ok(s)) = (std::env::var("MODUPDF_PYTHON"), std::env::var("MODUPDF_PYREAD")) {
        let (p, s) = (PathBuf::from(p), PathBuf::from(s));
        if p.is_file() && s.is_file() { return Some((p, s)); }
    }
    let mut dirs = vec![];
    if let Some(d) = EXTRA.get() { dirs.extend(d.iter().cloned()); }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(d) = exe.parent() { dirs.push(d.join("python")); dirs.push(d.join("resources").join("python")); }
    }
    for d in dirs {
        let (p, s) = (d.join(exe_name()), d.join("read_file.py"));
        if p.is_file() && s.is_file() { return Some((p, s)); }
    }
    None
}

const LIMIT: usize = 1 << 30;
const TIMEOUT: Duration = Duration::from_secs(120);

pub fn read_via_python(path: &Path) -> Result<Vec<u8>, String> {
    let (py, script) = find().ok_or_else(|| "Python 보조 읽기용 python.exe가 설치돼 있지 않습니다".to_string())?;
    let mut cmd = Command::new(&py);
    cmd.arg(&script).arg(path).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)] { use std::os::windows::process::CommandExt; cmd.creation_flags(0x0800_0000); }
    let mut child = cmd.spawn().map_err(|e| format!("python.exe를 실행하지 못했습니다: {e}"))?;
    let mut out = child.stdout.take().ok_or("표준 출력을 열지 못했습니다")?;
    let mut err = child.stderr.take().ok_or("표준 오류를 열지 못했습니다")?;
    let t_err = std::thread::spawn(move || { let mut s = String::new(); let _ = err.by_ref().take(4096).read_to_string(&mut s); s });
    let t_out = std::thread::spawn(move || { let mut v = Vec::new(); let _ = out.by_ref().take(LIMIT as u64 + 1).read_to_end(&mut v); v });
    let t0 = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if t0.elapsed() > TIMEOUT => { let _ = child.kill(); return Err("Python 보조 읽기가 시간 안에 끝나지 않았습니다".into()); }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(e) => return Err(format!("python.exe 상태를 확인하지 못했습니다: {e}")),
        }
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    let bytes = t_out.join().map_err(|_| "읽기 스레드가 멈췄습니다")?;
    let stderr = t_err.join().unwrap_or_default();
    if !status.success() { return Err(format!("python.exe가 실패했습니다(코드 {}): {}", status.code().map(|c| c.to_string()).unwrap_or_else(|| "?".into()), stderr.trim())); }
    if bytes.len() > LIMIT { return Err("파일이 너무 큽니다(1GB 초과)".into()); }
    Ok(bytes)
}
