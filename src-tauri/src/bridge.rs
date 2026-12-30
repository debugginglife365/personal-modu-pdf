//! 모두의 캡쳐가 보낸 그림 받기.
//! `%LOCALAPPDATA%\ModuBridge\pdf` 아래 파일로만 주고받는다(네트워크 없음).
//! `active`에 마지막으로 쓴 창의 pid를 적고, 캡쳐는 `inbox\<pid>\`에 요청을 둔다.
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use tauri::{AppHandle, Emitter, Manager};

use crate::state::AppState;

fn root() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("ModuBridge").join("pdf"))
}

/// 캡쳐가 둔 그림인가(그 밖의 경로는 받지 않는다)
pub fn is_capture(path: &Path) -> bool {
    let Some(files) = root().map(|r| r.join("files")) else { return false };
    path.parent() == Some(files.as_path()) && path.extension().is_some_and(|e| e.eq_ignore_ascii_case("png"))
}

pub fn mark_active() {
    let Some(root) = root() else { return };
    let _ = std::fs::create_dir_all(&root);
    let _ = std::fs::write(root.join("active"), std::process::id().to_string());
}

#[derive(serde::Deserialize, serde::Serialize, Clone)]
struct Request {
    path: PathBuf,
    mode: String,
}

/// 화면이 받을 준비를 마친 뒤 부른다.
#[tauri::command]
pub fn capture_ready(app: AppHandle) {
    static STARTED: AtomicBool = AtomicBool::new(false);
    let Some(inbox) = root().map(|r| r.join("inbox").join(std::process::id().to_string())) else { return };
    if STARTED.swap(true, Ordering::SeqCst) || std::fs::create_dir_all(&inbox).is_err() {
        return;
    }
    mark_active();
    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_millis(300));
        for entry in std::fs::read_dir(&inbox).into_iter().flatten().flatten() {
            let file = entry.path();
            if !file.extension().is_some_and(|e| e == "json") {
                continue;
            }
            let request = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice::<Request>(&b).ok());
            let _ = std::fs::remove_file(&file);
            let Some(r) = request.filter(|r| is_capture(&r.path) && r.path.is_file()) else { continue };
            if let Ok(mut allow) = app.state::<AppState>().allow.lock() {
                allow.allow_file(&r.path);
            }
            let _ = app.emit("capture-open", r);
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
        }
    });
}
