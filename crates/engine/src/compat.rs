//! 호환 읽기: 문서 보안(DRM) 프로그램은 허용된 프로그램에게만 파일을 복호화해 준다.
//! 직접 읽은 내용이 PDF가 아니면, 함께 설치된 python.exe(공식 embeddable 배포판)로 파일을 읽어 내용만 받아 온다.
//! 파일을 새로 만들거나 바꾸지 않고, 표준 출력으로 받은 바이트를 메모리에서만 쓴다.
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

static EXTRA: OnceLock<Vec<PathBuf>> = OnceLock::new();
pub fn set_search_dirs(d: Vec<PathBuf>) {
    let _ = EXTRA.set(d);
}

fn exe_name() -> &'static str {
    if cfg!(windows) {
        "python.exe"
    } else {
        "python3"
    }
}

/// (python 실행 파일, 읽기 스크립트). 시험·개발용으로 MODUPDF_PYTHON / MODUPDF_PYREAD 환경 변수를 쓸 수 있다.
pub fn find() -> Option<(PathBuf, PathBuf)> {
    if let (Ok(p), Ok(s)) = (std::env::var("MODUPDF_PYTHON"), std::env::var("MODUPDF_PYREAD")) {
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
    for d in dirs {
        let (p, s) = (d.join(exe_name()), d.join("read_file.py"));
        if p.is_file() && s.is_file() {
            return Some((p, s));
        }
    }
    None
}

const LIMIT: usize = 1 << 30; // 1GB
const TIMEOUT: Duration = Duration::from_secs(120);

/// 호환 읽기로 파일 내용을 받는다. 실패하면 사람이 읽을 이유를 돌려준다.
pub fn read_via_python(path: &Path) -> Result<Vec<u8>, String> {
    let (py, script) = find().ok_or_else(|| "호환 읽기용 python.exe가 설치돼 있지 않습니다".to_string())?;
    let mut cmd = Command::new(&py);
    cmd.arg(&script).arg(path).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = cmd.spawn().map_err(|e| format!("python.exe를 실행하지 못했습니다(보안 프로그램이 막았을 수 있습니다): {e}"))?;
    let mut out = child.stdout.take().ok_or("표준 출력을 열지 못했습니다")?;
    let mut err = child.stderr.take().ok_or("표준 오류를 열지 못했습니다")?;
    let t_err = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = err.by_ref().take(4096).read_to_string(&mut s);
        s
    });
    let t0 = Instant::now();
    let t_out = std::thread::spawn(move || {
        let mut v = Vec::new();
        let _ = out.by_ref().take(LIMIT as u64 + 1).read_to_end(&mut v);
        v
    });
    // 시간 제한
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if t0.elapsed() > TIMEOUT => {
                let _ = child.kill();
                return Err("호환 읽기가 시간 안에 끝나지 않았습니다".into());
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(e) => return Err(format!("python.exe 상태를 확인하지 못했습니다: {e}")),
        }
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    let bytes = t_out.join().map_err(|_| "읽기 스레드가 멈췄습니다")?;
    let stderr = t_err.join().unwrap_or_default();
    if !status.success() {
        return Err(format!("python.exe가 실패했습니다(코드 {}): {}", status.code().map(|c| c.to_string()).unwrap_or_else(|| "?".into()), stderr.trim()));
    }
    if bytes.len() > LIMIT {
        return Err("파일이 너무 큽니다(1GB 초과)".into());
    }
    Ok(bytes)
}
