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

/// 오류와 그 원인 사슬을 한 줄로 만든다("error sending request" 만으로는 원인을 알 수 없다).
fn chain(e: &dyn std::error::Error) -> String {
    let mut s = e.to_string();
    let mut cur = e.source();
    while let Some(c) = cur {
        let t = c.to_string();
        if !s.contains(&t) {
            s.push_str(" ← ");
            s.push_str(&t);
        }
        cur = c.source();
    }
    s
}

const NET_HINT: &str = " (설정의 \"환경 점검\"에서 \"업데이트용\" 항목으로 막힌 곳을 볼 수 있습니다)";

/// Windows 인터넷 옵션의 프록시 설정을 읽는다(고정 프록시, 자동 구성 스크립트 PAC).
fn proxy_info() -> (String, bool) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let out = std::process::Command::new("reg")
            .args(["query", r"HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings"])
            .creation_flags(0x0800_0000)
            .output();
        let text = match out {
            Ok(o) => String::from_utf8_lossy(&o.stdout).to_string(),
            Err(e) => return (format!("프록시 설정을 읽지 못했습니다({e})"), false),
        };
        let val = |key: &str| -> Option<String> {
            text.lines().find_map(|l| {
                let t: Vec<&str> = l.split_whitespace().collect();
                (t.len() >= 3 && t[0].eq_ignore_ascii_case(key)).then(|| t[2..].join(" "))
            })
        };
        let enabled = val("ProxyEnable").map(|v| v.ends_with('1')).unwrap_or(false);
        let server = if enabled { val("ProxyServer") } else { None };
        let pac = val("AutoConfigURL");
        let auto = val("AutoDetect").map(|v| v.ends_with('1')).unwrap_or(false);
        let mut parts = Vec::new();
        parts.push(match &server { Some(s) => format!("고정 프록시 {s}"), None => "고정 프록시 없음".to_string() });
        if let Some(p) = &pac { parts.push(format!("자동 구성 스크립트(PAC) {p}")); }
        if auto { parts.push("프록시 자동 감지 켜짐".to_string()); }
        (parts.join(" · "), pac.is_some() || auto)
    }
    #[cfg(not(windows))]
    {
        ("Windows에서만 확인합니다".to_string(), false)
    }
}

/// 프록시에 `CONNECT github.com:443`을 보내 보고 응답 줄로 판단한다(문서·개인 정보는 보내지 않는다).
fn connect_via_proxy(px: &str) -> (bool, String) {
    use std::io::{Read, Write};
    use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
    use std::time::Duration;
    let hostport = px.trim_start_matches("http://");
    let addrs: Vec<SocketAddr> = match hostport.to_socket_addrs() {
        Ok(a) => a.collect(),
        Err(e) => return (false, format!("프록시 주소를 찾지 못했습니다({e})")),
    };
    let mut conn = None;
    let mut last = String::new();
    for a in addrs.iter().take(2) {
        match TcpStream::connect_timeout(a, Duration::from_secs(5)) {
            Ok(x) => {
                conn = Some(x);
                break;
            }
            Err(e) => last = format!("{a}: {e}"),
        }
    }
    let Some(mut s) = conn else { return (false, format!("프록시 {hostport}에 연결하지 못했습니다 ({last})")) };
    let _ = s.set_read_timeout(Some(Duration::from_secs(6)));
    let _ = s.set_write_timeout(Some(Duration::from_secs(5)));
    if let Err(e) = s.write_all(b"CONNECT github.com:443 HTTP/1.1\r\nHost: github.com:443\r\n\r\n") {
        return (false, format!("프록시에 요청을 보내지 못했습니다({e})"));
    }
    let mut buf = [0u8; 256];
    let n = s.read(&mut buf).unwrap_or(0);
    let head = String::from_utf8_lossy(&buf[..n]).to_string();
    let line = head.lines().next().unwrap_or("").trim().to_string();
    if line.contains(" 200") {
        (true, format!("프록시 {hostport}를 거쳐 연결됩니다 ({line})"))
    } else if line.contains(" 407") {
        (false, format!("프록시 {hostport}가 로그인(인증)을 요구합니다 ({line}). 앱은 아직 Windows 통합 인증 프록시를 따르지 못합니다"))
    } else if line.is_empty() {
        (false, format!("프록시 {hostport}가 응답하지 않았습니다"))
    } else {
        (false, format!("프록시 {hostport}의 응답: {line} (이 주소를 막았을 수 있습니다)"))
    }
}

/// 업데이트 서버(GitHub)까지 어디서 막히는지 단계별로 확인한다. 문서나 개인 정보는 보내지 않는다.
pub fn net_checks() -> Vec<modupdf_engine::diag::CheckItem> {
    use modupdf_engine::diag::CheckItem;
    use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
    use std::time::{Duration, Instant};
    let mk = |n: &str, ok: bool, d: String| CheckItem { name: format!("업데이트용 · {n}"), ok, detail: d };
    let mut v = Vec::new();
    let addrs: Vec<SocketAddr> = match ("github.com", 443).to_socket_addrs() {
        Ok(a) => a.collect(),
        Err(e) => {
            v.push(mk("GitHub 주소 찾기(DNS)", false, format!("실패: {e}. 이 PC에서 이름 해석이 안 되거나 프록시를 거쳐야 하는 망입니다")));
            Vec::new()
        }
    };
    if !addrs.is_empty() {
        v.push(mk("GitHub 주소 찾기(DNS)", true, addrs.iter().map(|a| a.ip().to_string()).collect::<Vec<_>>().join(", ")));
    }
    let mut direct_ok = false;
    let mut direct_detail = String::new();
    if !addrs.is_empty() {
        let t0 = Instant::now();
        let mut last = String::new();
        for a in addrs.iter().take(2) {
            match TcpStream::connect_timeout(a, Duration::from_secs(4)) {
                Ok(_) => {
                    direct_ok = true;
                    break;
                }
                Err(e) => last = format!("{a}: {e}"),
            }
        }
        direct_detail = if direct_ok { format!("연결됨 ({} ms)", t0.elapsed().as_millis()) } else { format!("직접 연결이 막혀 있습니다 ({last})") };
    }
    // Windows가 알려 주는 프록시(PAC·자동 감지·고정)와 그 프록시를 거친 연결
    let (reg_info, _may_pac) = proxy_info();
    let plan = modupdf_engine::netproxy::proxy_for_url("https://github.com/");
    let via = plan.proxy.as_deref().map(connect_via_proxy);
    let via_ok = via.as_ref().map(|x| x.0).unwrap_or(false);
    if !addrs.is_empty() {
        // 직접 연결이 막혀 있어도 프록시로 연결되면 업데이트는 되므로 문제로 세지 않는다
        let ok = direct_ok || via_ok;
        let d = if direct_ok { direct_detail } else if via_ok { format!("{direct_detail}. 프록시를 거치면 연결되므로 업데이트에는 문제가 없습니다") } else { format!("{direct_detail}. 브라우저는 열리는데 여기만 막히면 프록시를 거쳐야 하는 망입니다") };
        v.push(mk("GitHub 직접 연결(443)", ok, d));
    }
    let proxy_ok = plan.proxy.is_some() || !(reg_info.contains("PAC") || reg_info.contains("자동 감지")) || direct_ok;
    v.push(mk("Windows 프록시 설정", proxy_ok, format!("{reg_info} · {}", plan.note)));
    if let Some((ok, d)) = via {
        v.push(mk("프록시를 거친 GitHub 연결", ok, d));
    }
    v
}

pub async fn check(app: &AppHandle) -> Result<(UpdateInfo, Option<tauri_plugin_updater::Update>)> {
    let ep = endpoint()?;
    // 회사망의 프록시(PAC·자동 감지)는 Windows에게 물어서 따른다. 알아낸 게 없으면 기존처럼 시스템 설정을 쓴다.
    let ep_str = ep.to_string();
    let plan = tauri::async_runtime::spawn_blocking(move || modupdf_engine::netproxy::proxy_for_url(&ep_str)).await.unwrap_or_default();
    let mut builder = app
        .updater_builder()
        .endpoints(vec![ep])
        .map_err(|e| Error::internal(format!("업데이트 설정 오류: {e}")))?
        .timeout(std::time::Duration::from_secs(15));
    if let Some(px) = plan.proxy.as_deref().and_then(|p| p.parse::<tauri::Url>().ok()) {
        builder = builder.proxy(px);
    }
    let updater = builder.build().map_err(|e| Error::internal(format!("업데이트 설정 오류: {e}")))?;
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
        Err(e) => Err(Error::new("NETWORK", format!("업데이트를 확인하지 못했습니다: {}{NET_HINT}", chain(&e)))),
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
        .map_err(|e| Error::new("NETWORK", format!("업데이트를 내려받지 못했습니다: {}{NET_HINT}", chain(&e))))?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::fmt;

    #[derive(Debug)]
    struct Inner;
    impl fmt::Display for Inner { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "connection refused") } }
    impl std::error::Error for Inner {}
    #[derive(Debug)]
    struct Outer(Inner);
    impl fmt::Display for Outer { fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "error sending request") } }
    impl std::error::Error for Outer { fn source(&self) -> Option<&(dyn std::error::Error + 'static)> { Some(&self.0) } }

    #[test]
    fn error_chain_shows_root_cause() {
        assert_eq!(chain(&Outer(Inner)), "error sending request ← connection refused");
    }

    #[test]
    fn net_checks_report_each_step() {
        let v = net_checks();
        assert!(v.len() >= 2 && v.iter().all(|i| i.name.starts_with("업데이트용 · ")), "{v:?}");
        assert!(v.iter().any(|i| i.name.contains("프록시")));
        for i in &v { println!("{} | {} | {}", i.ok, i.name, i.detail); }
    }
}
