//! 업데이트: GitHub Releases의 latest.json을 확인한다. 사용자가 버튼을 눌러야만 설치하고, 문서·서명·파일 이름은 보내지 않는다.
use crate::state::{lock, AppState};
use modupdf_engine::error::{Error, Result};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_updater::UpdaterExt;

/// 빌드할 때 `MODUPDF_RELEASE_REPO=owner/repo` 환경 변수로 지정한다(저장소를 만든 뒤 채움).
pub fn release_repo() -> &'static str {
    option_env!("MODUPDF_RELEASE_REPO").unwrap_or("OWNER/REPO")
}

fn endpoint() -> Result<tauri::Url> {
    let repo = release_repo();
    if repo == "OWNER/REPO" || !repo.contains('/') {
        return Err(Error::new("INVALID_ARG", "업데이트 저장소가 아직 설정되지 않았습니다(빌드 때 MODUPDF_RELEASE_REPO 지정)"));
    }
    format!("https://github.com/{repo}/releases/latest/download/latest.json").parse().map_err(|_| Error::internal("업데이트 주소가 올바르지 않습니다"))
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub available: bool,
    pub current_version: String,
    pub version: Option<String>,
    pub notes: Option<String>,
    pub date: Option<String>,
    pub elapsed_ms: u64,
}

pub async fn check(app: &AppHandle) -> Result<(UpdateInfo, Option<tauri_plugin_updater::Update>)> {
    let ep = endpoint()?;
    let updater = app
        .updater_builder()
        .endpoints(vec![ep])
        .map_err(|e| Error::internal(format!("업데이트 설정 오류: {e}")))?
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .map_err(|e| Error::internal(format!("업데이트 설정 오류: {e}")))?;
    let current = app.package_info().version.to_string();
    let t0 = std::time::Instant::now();
    let res = updater.check().await;
    let elapsed_ms = t0.elapsed().as_millis() as u64;
    match res {
        Ok(Some(u)) => {
            let info = UpdateInfo { available: true, current_version: current, version: Some(u.version.clone()), notes: u.body.clone(), date: u.date.map(|d| d.to_string()), elapsed_ms };
            Ok((info, Some(u)))
        }
        Ok(None) => Ok((UpdateInfo { available: false, current_version: current, version: None, notes: None, date: None, elapsed_ms }, None)),
        Err(e) => Err(Error::new("NETWORK", format!("업데이트를 확인하지 못했습니다: {e}"))),
    }
}

#[tauri::command]
pub async fn update_check(app: AppHandle, state: State<'_, AppState>) -> Result<UpdateInfo> {
    let (info, u) = check(&app).await?;
    *lock(&state.pending_update)? = u;
    Ok(info)
}

/// 사용자가 "업데이트" 버튼을 눌렀을 때만 호출된다. 내려받기만 하고 설치는 하지 않는다(설치는 `update_install`).
/// 서명 검증은 설치 때 플러그인이 공개키로 수행한다.
#[tauri::command]
pub async fn update_download(app: AppHandle, state: State<'_, AppState>) -> Result<()> {
    let pending = lock(&state.pending_update)?.take();
    let u = match pending {
        Some(u) => u,
        None => check(&app).await?.1.ok_or_else(|| Error::invalid("내려받을 새 버전이 없습니다"))?,
    };
    let app2 = app.clone();
    let mut downloaded: u64 = 0;
    let bytes = u
        .download(
            move |chunk, total| {
                downloaded += chunk as u64;
                let _ = app2.emit("update-progress", serde_json::json!({"downloaded": downloaded, "total": total}));
            },
            || {},
        )
        .await
        .map_err(|e| Error::new("NETWORK", format!("업데이트를 내려받지 못했습니다: {e}")))?;
    *lock(&state.pending_bytes)? = Some(bytes);
    *lock(&state.pending_update)? = Some(u);
    Ok(())
}

/// 내려받은 파일을 설치하고 앱을 다시 시작한다. UI는 사용자가 "설치하고 다시 시작"을 눌렀을 때만 부른다.
#[tauri::command]
pub async fn update_install(app: AppHandle, state: State<'_, AppState>) -> Result<()> {
    let bytes = lock(&state.pending_bytes)?.take().ok_or_else(|| Error::invalid("먼저 업데이트를 내려받아야 합니다"))?;
    let u = lock(&state.pending_update)?.take().ok_or_else(|| Error::invalid("설치할 새 버전 정보가 없습니다"))?;
    u.install(bytes).map_err(|e| Error::new("NETWORK", format!("업데이트 설치에 실패했습니다: {e}")))?;
    app.restart();
}

#[tauri::command]
pub fn open_releases_page() -> Result<()> {
    let repo = release_repo();
    if repo == "OWNER/REPO" {
        return Err(Error::new("INVALID_ARG", "업데이트 저장소가 아직 설정되지 않았습니다"));
    }
    opener::open(format!("https://github.com/{repo}/releases")).map_err(|e| Error::internal(format!("브라우저를 열지 못했습니다: {e}")))
}

/// (사용 안 함) 시작 확인은 UI가 이벤트 리스너를 단 뒤 `update_check`로 직접 한다(이벤트 유실 방지).
#[allow(dead_code)]
pub fn check_on_start(app: AppHandle) {
    let on = app.state::<AppState>().settings.lock().map(|s| s.check_updates_on_start).unwrap_or(false);
    if !on || endpoint().is_err() {
        return;
    }
    tauri::async_runtime::spawn(async move {
        if let Ok((info, u)) = check(&app).await {
            if info.available {
                if let Ok(mut p) = app.state::<AppState>().pending_update.lock() {
                    *p = u;
                }
                let _ = app.emit("update-available", serde_json::json!({"version": info.version, "notes": info.notes}));
            }
        }
    });
}
