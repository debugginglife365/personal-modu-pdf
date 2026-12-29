//! 앱 전체 상태: 세션, 허용 경로 목록, 보관함, 설정.
use modupdf_engine::error::{Error, Result};
use modupdf_engine::settings::{self, Settings};
use modupdf_engine::types::OpenResult;
use modupdf_engine::vault::{self, Vault};
use modupdf_engine::Session;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// 사용자가 고른 경로만 읽고 쓰게 하는 허용 목록.
/// 대화상자(pick_*), 파일 끌어놓기, 실행 인자로 들어온 경로만 등록된다.
#[derive(Default)]
pub struct Allow {
    files: HashSet<PathBuf>,
    dirs: HashSet<PathBuf>,
}

fn norm(p: &Path) -> PathBuf {
    std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf())
}

impl Allow {
    pub fn allow_file(&mut self, p: &Path) {
        self.files.insert(norm(p));
    }
    pub fn allow_dir(&mut self, p: &Path) {
        self.dirs.insert(norm(p));
    }
    pub fn check_read(&self, p: &str) -> Result<PathBuf> {
        let n = norm(Path::new(p));
        if self.files.contains(&n) {
            Ok(n)
        } else {
            Err(Error::new("PATH_NOT_ALLOWED", "사용자가 고르지 않은 파일은 열 수 없습니다"))
        }
    }
    /// 저장: 고른 파일 경로이거나, 고른 폴더 바로 아래의 파일
    pub fn check_write(&self, p: &str) -> Result<PathBuf> {
        let n = norm(Path::new(p));
        if self.files.contains(&n) || n.parent().map(|d| self.dirs.contains(d)).unwrap_or(false) {
            Ok(n)
        } else {
            Err(Error::new("PATH_NOT_ALLOWED", "사용자가 고르지 않은 위치에는 저장할 수 없습니다"))
        }
    }
    pub fn check_dir(&self, p: &str) -> Result<PathBuf> {
        let n = norm(Path::new(p));
        if self.dirs.contains(&n) {
            Ok(n)
        } else {
            Err(Error::new("PATH_NOT_ALLOWED", "사용자가 고르지 않은 폴더입니다"))
        }
    }
}

pub struct Preopen {
    pub paths: Vec<PathBuf>,
    pub job: std::thread::JoinHandle<OpenResult>,
}

pub struct AppState {
    pub session: Mutex<Session>,
    pub allow: Mutex<Allow>,
    pub vault: Vault,
    pub settings_path: Option<PathBuf>,
    pub settings: Mutex<Settings>,
    pub launch_paths: Mutex<Vec<String>>,
    /// 화면이 시작 파일을 가져갔는가
    pub ui_ready: std::sync::atomic::AtomicBool,
    /// 실행 인자로 받은 파일을 화면이 뜨는 동안 미리 여는 작업
    pub preopen: Mutex<Option<Preopen>>,
    pub pending_update: Mutex<Option<tauri_plugin_updater::Update>>,
    pub pending_bytes: Mutex<Option<Vec<u8>>>,
}

impl AppState {
    pub fn new() -> Self {
        let sp = settings::default_path();
        let st = sp.as_deref().map(settings::load).unwrap_or_default();
        let vdir = vault::default_dir().unwrap_or_else(|| std::env::temp_dir().join("ModuPDF-vault-disabled"));
        AppState {
            session: Mutex::new(Session::new()),
            allow: Mutex::new(Allow::default()),
            vault: Vault::new(vdir, vault::default_store()),
            settings_path: sp,
            settings: Mutex::new(st),
            launch_paths: Mutex::new(vec![]),
            ui_ready: Default::default(),
            preopen: Mutex::new(None),
            pending_update: Mutex::new(None),
            pending_bytes: Mutex::new(None),
        }
    }

    /// 앱 종료 때 메모리의 비밀(API 키)을 지운다
    pub fn wipe_secrets(&self) {
        if let Ok(mut s) = self.session.lock() {
            if let Some(k) = s.api_key.take() {
                let mut b = k.into_bytes();
                for x in b.iter_mut() {
                    // SAFETY: 유효한 &mut u8
                    unsafe { std::ptr::write_volatile(x, 0) };
                }
            }
        }
    }
}

pub fn lock<'a, T>(m: &'a Mutex<T>) -> Result<std::sync::MutexGuard<'a, T>> {
    m.lock().map_err(|_| Error::internal("내부 상태가 손상되었습니다. 앱을 다시 시작하세요."))
}
