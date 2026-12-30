//! qpdf CLI 실행(암호·복구·최적화·평면화). 동봉 실행 파일을 찾고 없으면 PATH를 쓴다.
use crate::error::{Error, Result};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

static EXTRA: OnceLock<Vec<PathBuf>> = OnceLock::new();
pub fn set_search_dirs(d: Vec<PathBuf>) {
    let _ = EXTRA.set(d);
}

fn exe_name() -> &'static str {
    if cfg!(windows) {
        "qpdf.exe"
    } else {
        "qpdf"
    }
}

pub fn find() -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = vec![];
    if let Ok(p) = std::env::var("MODUPDF_QPDF") {
        let p = PathBuf::from(p);
        if p.is_file() {
            return Some(p);
        }
        dirs.push(p);
    }
    if let Some(d) = EXTRA.get() {
        dirs.extend(d.iter().cloned());
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(d) = exe.parent() {
            dirs.push(d.join("qpdf").join("bin"));
            dirs.push(d.join("resources").join("qpdf").join("bin"));
            dirs.push(d.join("resources").join("qpdf"));
            dirs.push(d.to_path_buf());
        }
    }
    for d in dirs {
        let f = d.join(exe_name());
        if f.is_file() {
            return Some(f);
        }
    }
    // PATH
    if let Some(paths) = std::env::var_os("PATH") {
        for d in std::env::split_paths(&paths) {
            let f = d.join(exe_name());
            if f.is_file() {
                return Some(f);
            }
        }
    }
    None
}

pub fn available() -> bool {
    find().is_some()
}

/// qpdf를 실제로 실행해 버전을 읽는다. 실행이 막히면 사유(운영체제 오류)를 돌려준다.
pub fn run_version(q: &Path) -> std::result::Result<String, String> {
    let mut c = Command::new(q);
    c.arg("--version").stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    let out = c.output().map_err(|e| format!("{e}"))?;
    String::from_utf8_lossy(&out.stdout).lines().next().map(|s| s.to_string()).ok_or_else(|| "버전 출력이 비어 있습니다".to_string())
}

pub fn version() -> Option<String> {
    run_version(&find()?).ok()
}

fn cmd() -> Result<Command> {
    let q = find().ok_or_else(|| Error::new("QPDF_MISSING", "qpdf를 찾을 수 없습니다. 설치가 손상되었거나 이 기능에 필요한 구성 요소가 빠져 있습니다."))?;
    let mut c = Command::new(q);
    c.stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    Ok(c)
}

/// qpdf 종료 코드: 0 성공, 3 경고(출력은 만들어짐), 2 오류
fn run(c: &mut Command) -> Result<(i32, String)> {
    let out = c.output().map_err(|e| Error::new("QPDF_BLOCKED", "복구 도구(qpdf.exe)를 실행하지 못했습니다. 보안 프로그램이 실행을 막았을 수 있습니다.").with_detail(format!("{e}")))?;
    let code = out.status.code().unwrap_or(-1);
    let msg = String::from_utf8_lossy(&out.stderr).to_string();
    Ok((code, msg))
}

fn check(code: i32, msg: &str, what: &str) -> Result<()> {
    if code == 0 || code == 3 {
        Ok(())
    } else if msg.contains("invalid password") {
        Err(Error::new("PASSWORD_WRONG", "암호가 맞지 않습니다"))
    } else {
        Err(Error::new("CORRUPT", format!("{what}에 실패했습니다")).with_detail(msg.lines().take(3).collect::<Vec<_>>().join(" / ")))
    }
}

/// 손상된 PDF를 복구해 새 파일로 쓴다(끝부분 잘림·xref 손상 대응).
pub fn repair(input: &Path, output: &Path, password: Option<&str>) -> Result<()> {
    let mut c = cmd()?;
    if let Some(p) = password {
        c.arg(format!("--password={p}"));
    }
    c.arg("--").arg(input).arg(output);
    let (code, msg) = run(&mut c)?;
    check(code, &msg, "PDF 복구")
}

pub fn decrypt(input: &Path, output: &Path, password: &str) -> Result<()> {
    let mut c = cmd()?;
    c.arg(format!("--password={password}")).arg("--decrypt").arg("--").arg(input).arg(output);
    let (code, msg) = run(&mut c)?;
    check(code, &msg, "암호 해제")
}

pub fn encrypt(input: &Path, output: &Path, user: &str, owner: &str) -> Result<()> {
    let mut c = cmd()?;
    c.arg("--encrypt").arg(user).arg(if owner.is_empty() { user } else { owner }).arg("256").arg("--").arg(input).arg(output);
    let (code, msg) = run(&mut c)?;
    check(code, &msg, "암호 설정")
}

/// 열기 암호(비어도 됨)·소유자 암호와 사용 권한으로 잠근다
pub fn encrypt_perms(input: &Path, output: &Path, user: &str, owner: &str, allow_print: bool, allow_copy: bool, allow_edit: bool) -> Result<()> {
    let mut c = cmd()?;
    c.arg("--encrypt").arg(user).arg(owner).arg("256");
    c.arg(if allow_print { "--print=full" } else { "--print=none" });
    c.arg(if allow_copy { "--extract=y" } else { "--extract=n" });
    c.arg(if allow_edit { "--modify=all" } else { "--modify=none" });
    c.arg("--").arg(input).arg(output);
    let (code, msg) = run(&mut c)?;
    check(code, &msg, "권한 설정")
}

/// 다른 PDF의 한 쪽(page)을 모든 쪽(또는 첫 쪽) 위 또는 아래에 겹친다
pub fn stamp(base: &Path, other: &Path, output: &Path, page: usize, under: bool, first_only: bool) -> Result<()> {
    let mut c = cmd()?;
    c.arg(base).arg(if under { "--underlay" } else { "--overlay" }).arg(other);
    if first_only {
        c.arg("--to=1").arg(format!("--from={page}"));
    } else {
        c.arg("--from=").arg(format!("--repeat={page}"));
    }
    c.arg("--").arg(output);
    let (code, msg) = run(&mut c)?;
    check(code, &msg, "PDF 겹치기")
}

/// base의 각 쪽 위에 layer의 같은 번호 쪽을 겹친다(보이는 쪽 방향 기준으로 맞춘다)
pub fn overlay(base: &Path, layer: &Path, output: &Path) -> Result<()> {
    let mut c = cmd()?;
    c.arg(base).arg("--overlay").arg(layer).arg("--").arg(output);
    let (code, msg) = run(&mut c)?;
    check(code, &msg, "글자 층 얹기")
}

pub fn optimize(input: &Path, output: &Path) -> Result<()> {
    let mut c = cmd()?;
    c.args(["--object-streams=generate", "--recompress-flate", "--compression-level=9", "--stream-data=compress", "--"]).arg(input).arg(output);
    let (code, msg) = run(&mut c)?;
    check(code, &msg, "용량 최적화")
}

pub fn flatten_annotations(input: &Path, output: &Path) -> Result<()> {
    let mut c = cmd()?;
    c.args(["--generate-appearances", "--flatten-annotations=all", "--"]).arg(input).arg(output);
    let (code, msg) = run(&mut c)?;
    check(code, &msg, "양식 평면화")
}

/// 사람이 읽는 형태(QDF, 객체 스트림 해제)로 풀어 문자열 검사용 바이트를 돌려준다.
pub fn qdf_bytes(input: &Path, password: Option<&str>) -> Result<Vec<u8>> {
    let tmp = TempFile::new("qdf");
    let mut c = cmd()?;
    if let Some(p) = password {
        c.arg(format!("--password={p}"));
    }
    c.args(["--qdf", "--object-streams=disable", "--"]).arg(input).arg(tmp.path());
    let (code, msg) = run(&mut c)?;
    check(code, &msg, "구조 분석")?;
    tmp.read()
}

pub fn is_encrypted(input: &Path) -> bool {
    match cmd() {
        Ok(mut c) => {
            c.arg("--is-encrypted").arg(input);
            matches!(c.status().map(|s| s.code()), Ok(Some(0)))
        }
        Err(_) => false,
    }
}

/// 임시 파일 폴더. Linux는 `/tmp`를 다른 계정도 읽을 수 있어 `~/.cache/modupdf/tmp`(0700)를 쓴다.
pub fn temp_dir() -> PathBuf {
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        let base = std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")));
        if let Some(d) = base.map(|b| b.join("modupdf").join("tmp")) {
            if std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&d).is_ok() && std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o700)).is_ok() {
                return d;
            }
        }
    }
    std::env::temp_dir()
}

/// 문서 내용이 잠깐 디스크에 닿는 경우(qpdf, 외부 OCR 이미지)에만 쓰는 임시 파일. 닫히면 바로 지운다.
pub struct TempFile(PathBuf);
impl TempFile {
    pub fn new(tag: &str) -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static N: AtomicU64 = AtomicU64::new(0);
        TempFile(temp_dir().join(format!("modupdf-{}-{}-{}.tmp.pdf", std::process::id(), N.fetch_add(1, Ordering::Relaxed), tag)))
    }
    pub fn with_ext(tag: &str, ext: &str) -> Self {
        let t = Self::new(tag);
        TempFile(PathBuf::from(format!("{}.{}", t.0.display(), ext)))
    }
    pub fn path(&self) -> &Path {
        &self.0
    }
    pub fn write(&self, bytes: &[u8]) -> Result<()> {
        std::fs::write(&self.0, bytes).map_err(Error::from)
    }
    pub fn read(&self) -> Result<Vec<u8>> {
        std::fs::read(&self.0).map_err(Error::from)
    }
}
impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// 이전 실행이 비정상 종료돼 남긴 임시 파일 정리(앱 시작 때).
pub fn sweep_stale_temp() {
    if let Ok(rd) = std::fs::read_dir(temp_dir()) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if n.starts_with("modupdf-") && n.contains(".tmp") {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
}
