//! UI가 부르는 Tauri 명령 어댑터. 규격은 docs/API.md. 엔진(`modupdf-engine`)은 UI를 모르고, 여기서 경로 허용·이벤트·잠금만 처리한다.
use crate::state::{lock, AppState};
use modupdf_engine::error::{Error, Result};
use modupdf_engine::ocr::{self, CodexCli, EngineStatus, OcrEngineConfig, OcrPlan, OcrResult};
use modupdf_engine::session::{BlankSize, RepeatTarget};
use modupdf_engine::settings::Settings;
use modupdf_engine::tools::PaperSize;
use modupdf_engine::types::*;
use modupdf_engine::vault::{VaultItem, VaultStatus};
use modupdf_engine::table::{self, Table};
use modupdf_engine::{office, qpdf, text, tools};
use serde::Serialize;
use std::collections::HashMap;
use std::path::PathBuf;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;

type S<'a> = State<'a, AppState>;

/// 겹칠 PDF 경로는 사용자가 대화상자로 고른 파일만 읽는다
fn check_stamp(state: &S<'_>, opts: &mut SaveOptions) -> Result<()> {
    if let Some(st) = opts.stamp.as_mut() {
        st.path = lock(&state.allow)?.check_read(&st.path)?.display().to_string();
    }
    Ok(())
}

fn emit<T: Serialize + Clone>(app: &AppHandle, name: &str, payload: T) {
    let _ = app.emit(name, payload);
}

// ---------------------------------------------------------------- 대화상자

#[tauri::command]
pub async fn pick_open_files(app: AppHandle, state: S<'_>, kind: String, multiple: bool) -> Result<Vec<String>> {
    let exts: &[&str] = match kind.as_str() {
        "image" => &["png", "jpg", "jpeg", "bmp", "gif", "webp", "tif", "tiff"],
        "pdf" => &["pdf"],
        "office" => &["docx", "doc", "rtf", "pptx", "ppt"],
        _ => &[],
    };
    let mut b = app.dialog().file();
    if !exts.is_empty() {
        b = b.add_filter(match kind.as_str() { "image" => "이미지", "office" => "Word·PowerPoint", _ => "PDF" }, exts);
    }
    let picked: Vec<PathBuf> = if multiple {
        b.blocking_pick_files().unwrap_or_default().into_iter().filter_map(|f| f.into_path().ok()).collect()
    } else {
        b.blocking_pick_file().and_then(|f| f.into_path().ok()).into_iter().collect()
    };
    let mut allow = lock(&state.allow)?;
    for p in &picked {
        allow.allow_file(p);
    }
    Ok(picked.iter().map(|p| p.display().to_string()).collect())
}

#[tauri::command]
pub async fn pick_save_path(app: AppHandle, state: S<'_>, suggested_name: String, ext: String) -> Result<Option<String>> {
    // 개발용 자동 시험(디버그 빌드 + MODUPDF_E2E_DIR): 대화상자 없이 그 폴더 안에 저장한다.
    if cfg!(debug_assertions) && std::env::var("MODUPDF_E2E_JS").is_ok() {
        if let Ok(dir) = std::env::var("MODUPDF_E2E_DIR") {
            let p = std::path::Path::new(&dir).join(&suggested_name);
            lock(&state.allow)?.allow_file(&p);
            return Ok(Some(p.display().to_string()));
        }
    }
    let (label, exts): (&str, Vec<&str>) = match ext.as_str() {
        "txt" => ("텍스트", vec!["txt"]),
        "png" => ("PNG", vec!["png"]),
        "jpg" => ("JPEG", vec!["jpg"]),
        "docx" => ("Word 문서", vec!["docx"]),
        "pptx" => ("PowerPoint", vec!["pptx"]),
        "xlsx" => ("Excel", vec!["xlsx"]),
        _ => ("PDF", vec!["pdf"]),
    };
    let p = app.dialog().file().add_filter(label, &exts).set_file_name(suggested_name).blocking_save_file().and_then(|f| f.into_path().ok());
    if let Some(p) = &p {
        lock(&state.allow)?.allow_file(p);
    }
    Ok(p.map(|p| p.display().to_string()))
}

#[tauri::command]
pub async fn pick_folder(app: AppHandle, state: S<'_>) -> Result<Option<String>> {
    if cfg!(debug_assertions) && std::env::var("MODUPDF_E2E_JS").is_ok() {
        if let Ok(dir) = std::env::var("MODUPDF_E2E_DIR") {
            let p = std::path::Path::new(&dir).join("out_dir");
            let _ = std::fs::create_dir_all(&p);
            lock(&state.allow)?.allow_dir(&p);
            return Ok(Some(p.display().to_string()));
        }
    }
    let p = app.dialog().file().blocking_pick_folder().and_then(|f| f.into_path().ok());
    if let Some(p) = &p {
        lock(&state.allow)?.allow_dir(p);
    }
    Ok(p.map(|p| p.display().to_string()))
}

/// 설정의 최근 파일 목록에 있는 경로(전에 사용자가 고른 것)만 다시 허용한다.
#[tauri::command(async)]
pub fn allow_recent(state: S<'_>, path: String) -> Result<()> {
    let known = lock(&state.settings)?.recent_files.iter().any(|p| p == &path);
    if !known {
        return Err(Error::new("PATH_NOT_ALLOWED", "최근 파일 목록에 없는 경로입니다"));
    }
    lock(&state.allow)?.allow_file(std::path::Path::new(&path));
    Ok(())
}

/// 프로그램이 시작된 뒤 지난 시간(ms). 파일을 여는 데 오래 걸릴 때 어느 구간인지 화면에 알려 주는 데만 쓴다.
#[tauri::command]
pub fn uptime_ms() -> u64 {
    crate::STARTED.get().map(|t| t.elapsed().as_millis() as u64).unwrap_or(0)
}

#[tauri::command(async)]
pub fn take_launch_paths(state: S<'_>) -> Result<Vec<String>> {
    Ok(std::mem::take(&mut *lock(&state.launch_paths)?))
}

// ---------------------------------------------------------------- 문서

#[tauri::command]
pub async fn open_documents(app: AppHandle, state: S<'_>, paths: Vec<String>, passwords: Option<HashMap<String, String>>) -> Result<OpenResult> {
    let mut checked = vec![];
    let mut failed = vec![];
    {
        let allow = lock(&state.allow)?;
        for p in &paths {
            match allow.check_read(p) {
                Ok(n) => checked.push(n),
                Err(e) => failed.push(FailedOpen { path: p.clone(), code: e.code.into(), message: e.message, detail: e.detail }),
            }
        }
    }
    let pw: HashMap<String, String> = passwords.unwrap_or_default().into_iter().map(|(k, v)| (std::path::absolute(&k).map(|p| p.display().to_string()).unwrap_or(k), v)).collect();
    // 실행할 때 미리 열어 둔 것과 같은 요청이면 그 결과를 쓴다(다시 읽지 않는다)
    let pre = lock(&state.preopen)?.take_if(|p| pw.is_empty() && p.paths == checked);
    let mut r = match pre.and_then(|p| p.job.join().ok()) {
        Some(r) => r,
        None => lock(&state.session)?.open_documents(&checked, &pw),
    };
    r.failed.extend(failed);
    for w in &r.warnings {
        emit(&app, "doc-warning", serde_json::json!({"docId": w.doc_id, "message": w.message}));
    }
    // 최근 파일(경로만)
    if !r.opened.is_empty() {
        let mut st = lock(&state.settings)?;
        for d in &r.opened {
            if let Some(p) = &d.path {
                st.recent_files.retain(|x| x != p);
                st.recent_files.insert(0, p.clone());
            }
        }
        st.recent_files.truncate(10);
        if let Some(sp) = &state.settings_path {
            let _ = modupdf_engine::settings::save(sp, &st);
        }
    }
    Ok(r)
}

#[tauri::command(async)]
pub fn list_documents(state: S<'_>) -> Result<Vec<DocSummary>> {
    Ok(lock(&state.session)?.list_documents())
}

#[tauri::command(async)]
pub fn get_document(state: S<'_>, doc_id: u32) -> Result<DocState> {
    lock(&state.session)?.state(doc_id)
}

#[tauri::command(async)]
pub fn close_document(state: S<'_>, doc_id: u32) -> Result<()> {
    lock(&state.session)?.close_document(doc_id)
}

// ---------------------------------------------------------------- 쪽 편집

#[tauri::command(async)]
pub fn pages_set_deleted(state: S<'_>, doc_id: u32, page_ids: Vec<u64>, deleted: bool) -> Result<DocState> {
    lock(&state.session)?.pages_set_deleted(doc_id, &page_ids, deleted)
}

#[tauri::command(async)]
pub fn pages_rotate(state: S<'_>, doc_id: u32, page_ids: Vec<u64>, delta: i32) -> Result<DocState> {
    lock(&state.session)?.pages_rotate(doc_id, &page_ids, delta)
}

#[tauri::command(async)]
pub fn pages_move(state: S<'_>, doc_id: u32, page_ids: Vec<u64>, before_page_id: Option<u64>) -> Result<DocState> {
    lock(&state.session)?.pages_move(doc_id, &page_ids, before_page_id)
}

#[tauri::command(async)]
pub fn pages_reverse(state: S<'_>, doc_id: u32) -> Result<DocState> {
    lock(&state.session)?.pages_reverse(doc_id)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InsertResult {
    pub doc: DocState,
    pub new_page_ids: Vec<u64>,
    pub failed: Vec<FailedOpen>,
}

#[tauri::command(async)]
pub fn pages_duplicate(state: S<'_>, doc_id: u32, page_ids: Vec<u64>) -> Result<InsertResult> {
    let (doc, new_page_ids) = lock(&state.session)?.pages_duplicate(doc_id, &page_ids)?;
    Ok(InsertResult { doc, new_page_ids, failed: vec![] })
}

#[tauri::command(async)]
pub fn pages_insert_blank(state: S<'_>, doc_id: u32, before_page_id: Option<u64>, count: usize, size: BlankSize, like_page_id: Option<u64>) -> Result<InsertResult> {
    let (doc, new_page_ids) = lock(&state.session)?.pages_insert_blank(doc_id, before_page_id, count, size, like_page_id)?;
    Ok(InsertResult { doc, new_page_ids, failed: vec![] })
}

#[tauri::command(async)]
pub fn pages_insert_from_doc(state: S<'_>, doc_id: u32, before_page_id: Option<u64>, from_doc_id: u32, page_ids: Option<Vec<u64>>) -> Result<InsertResult> {
    let (doc, new_page_ids) = lock(&state.session)?.pages_insert_from_doc(doc_id, before_page_id, from_doc_id, page_ids.as_deref())?;
    Ok(InsertResult { doc, new_page_ids, failed: vec![] })
}

fn clip_owner(app: &AppHandle) -> Option<isize> {
    #[cfg(windows)]
    {
        use tauri::Manager;
        app.get_webview_window("main").and_then(|w| w.hwnd().ok()).map(|h| h.0 as isize)
    }
    #[cfg(not(windows))]
    {
        let _ = app;
        // Linux는 창 핸들이 필요 없다(clip.rs가 XDG_RUNTIME_DIR 파일을 쓴다)
        cfg!(target_os = "linux").then_some(0)
    }
}

#[tauri::command]
pub async fn pages_copy(app: AppHandle, state: S<'_>, doc_id: u32, page_ids: Vec<u64>) -> Result<modupdf_engine::clip::CopyResult> {
    let owner = clip_owner(&app);
    #[allow(unused_mut)]
    let mut r = lock(&state.session)?.pages_copy(doc_id, &page_ids, owner)?;
    #[cfg(target_os = "linux")]
    if let Some(payload) = modupdf_engine::clip::take_outbox() {
        if !crate::linux_clip::write_pages(&app, payload) {
            lock(&state.session)?.clip_unshared();
            r.shared = false;
        }
    }
    Ok(r)
}

#[tauri::command]
pub async fn pages_paste(app: AppHandle, state: S<'_>, doc_id: u32, before_page_id: Option<u64>) -> Result<InsertResult> {
    let owner = clip_owner(&app);
    #[cfg(target_os = "linux")]
    modupdf_engine::clip::set_inbox(crate::linux_clip::read_pages(&app));
    let (doc, new_page_ids) = lock(&state.session)?.pages_paste(doc_id, before_page_id, owner)?;
    Ok(InsertResult { doc, new_page_ids, failed: vec![] })
}

#[tauri::command]
pub async fn pages_insert_files(state: S<'_>, doc_id: u32, before_page_id: Option<u64>, paths: Vec<String>, passwords: Option<HashMap<String, String>>) -> Result<InsertResult> {
    let checked: Vec<PathBuf> = {
        let allow = lock(&state.allow)?;
        paths.iter().map(|p| allow.check_read(p)).collect::<Result<_>>()?
    };
    let pw: HashMap<String, String> = passwords.unwrap_or_default().into_iter().map(|(k, v)| (std::path::absolute(&k).map(|p| p.display().to_string()).unwrap_or(k), v)).collect();
    let (doc, new_page_ids, failed) = lock(&state.session)?.pages_insert_files(doc_id, before_page_id, &checked, &pw)?;
    Ok(InsertResult { doc, new_page_ids, failed })
}

#[tauri::command(async)]
pub fn pages_crop(state: S<'_>, doc_id: u32, page_ids: Vec<u64>, crop: Option<Margins>) -> Result<DocState> {
    lock(&state.session)?.pages_crop(doc_id, &page_ids, crop)
}

#[tauri::command(async)]
pub fn pages_adjust(state: S<'_>, doc_id: u32, page_ids: Vec<u64>, adjust: Option<Adjust>) -> Result<DocState> {
    lock(&state.session)?.pages_adjust(doc_id, &page_ids, adjust)
}

#[tauri::command(async)]
pub fn undo(state: S<'_>, doc_id: u32) -> Result<DocState> {
    lock(&state.session)?.undo(doc_id)
}

#[tauri::command(async)]
pub fn redo(state: S<'_>, doc_id: u32) -> Result<DocState> {
    lock(&state.session)?.redo(doc_id)
}

#[tauri::command(async)]
pub fn documents_merge(state: S<'_>, doc_ids: Vec<u32>, name: String, interleave: Option<bool>, reverse_second: Option<bool>) -> Result<DocState> {
    lock(&state.session)?.documents_merge_opts(&doc_ids, &name, interleave.unwrap_or(false), reverse_second.unwrap_or(false))
}

// ---------------------------------------------------------------- 오버레이·이미지

#[tauri::command(async)]
pub fn image_register(state: S<'_>, data_base64: String) -> Result<ImageInfo> {
    use base64::Engine as _;
    let bytes = base64::engine::general_purpose::STANDARD.decode(data_base64.trim()).map_err(|_| Error::invalid("이미지 데이터가 올바르지 않습니다"))?;
    if bytes.len() > 20 * 1024 * 1024 {
        return Err(Error::invalid("이미지가 너무 큽니다"));
    }
    lock(&state.session)?.image_register(&bytes)
}

/// 클립보드의 그림. as_page면 한 쪽짜리 문서로, 아니면 쪽 위에 올릴 그림으로 등록한다.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipImage {
    image: Option<ImageInfo>,
    doc: Option<DocState>,
}

#[tauri::command(async)]
pub fn clipboard_image(app: AppHandle, state: S<'_>, as_page: bool) -> Result<Option<ClipImage>> {
    // 그림이 없으면(글자나 복사한 쪽) None
    #[cfg(target_os = "linux")]
    let Some(rgba) = crate::linux_clip::read_image(&app) else { return Ok(None) };
    #[cfg(not(target_os = "linux"))]
    let rgba = {
        let _ = &app;
        let Ok(data) = arboard::Clipboard::new().and_then(|mut c| c.get_image()) else { return Ok(None) };
        image::RgbaImage::from_raw(data.width as u32, data.height as u32, data.bytes.into_owned()).ok_or_else(|| Error::invalid("클립보드 그림을 읽지 못했습니다"))?
    };
    let mut session = lock(&state.session)?;
    if !as_page {
        return Ok(Some(ClipImage { image: Some(session.image_store(rgba)?), doc: None }));
    }
    // 문서 만들기는 파일을 받으므로 잠깐 썼다가 바로 지운다
    let path = qpdf::temp_dir().join(format!("modupdf-paste-{}-{}.png", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0)));
    rgba.save(&path).map_err(|e| Error::internal(e.to_string()))?;
    let doc = session.images_to_document(std::slice::from_ref(&path), PaperSize::Fit, 0.0, "붙여넣은 그림.pdf");
    let _ = std::fs::remove_file(&path);
    Ok(Some(ClipImage { image: None, doc: Some(doc?) }))
}

#[tauri::command(async)]
pub fn image_register_file(state: S<'_>, path: String) -> Result<ImageInfo> {
    let p = lock(&state.allow)?.check_read(&path)?;
    let bytes = std::fs::read(p)?;
    lock(&state.session)?.image_register(&bytes)
}

#[tauri::command(async)]
pub fn image_prepare(state: S<'_>, image_id: u32, remove_white: bool, threshold: Option<u8>, trim: bool) -> Result<ImageInfo> {
    lock(&state.session)?.image_prepare(image_id, remove_white, threshold.unwrap_or(235), trim)
}

#[tauri::command(async)]
pub fn overlay_add(state: S<'_>, doc_id: u32, page_id: u64, overlay: Overlay) -> Result<Overlay> {
    lock(&state.session)?.overlay_add(doc_id, page_id, overlay)
}

#[tauri::command(async)]
pub fn overlay_update(state: S<'_>, doc_id: u32, page_id: u64, overlay: Overlay) -> Result<Overlay> {
    lock(&state.session)?.overlay_update(doc_id, page_id, overlay)
}

#[tauri::command(async)]
pub fn overlay_remove(state: S<'_>, doc_id: u32, page_id: u64, overlay_id: u64) -> Result<()> {
    lock(&state.session)?.overlay_remove(doc_id, page_id, overlay_id)
}

#[tauri::command(async)]
pub fn overlay_clear(state: S<'_>, doc_id: u32, page_id: u64, only_masks: Option<bool>) -> Result<usize> {
    lock(&state.session)?.overlays_clear(doc_id, page_id, only_masks.unwrap_or(false))
}

#[tauri::command(async)]
pub fn overlay_repeat(state: S<'_>, doc_id: u32, page_id: u64, overlay_id: u64, target: RepeatTarget) -> Result<Vec<u64>> {
    lock(&state.session)?.overlay_repeat(doc_id, page_id, overlay_id, target)
}

#[tauri::command(async)]
pub fn overlay_get_images(state: S<'_>) -> Result<HashMap<u32, serde_json::Value>> {
    let s = lock(&state.session)?;
    Ok(s.images.iter().map(|(k, v)| (*k, serde_json::json!({"wPx": v.w, "hPx": v.h}))).collect())
}

// ---------------------------------------------------------------- 서명 보관함

#[tauri::command(async)]
pub fn vault_list(state: S<'_>) -> Result<Vec<VaultItem>> {
    Ok(state.vault.list())
}

#[tauri::command(async)]
pub fn vault_add(state: S<'_>, name: String, kind: String, data_base64: String) -> Result<VaultItem> {
    use base64::Engine as _;
    let bytes = base64::engine::general_purpose::STANDARD.decode(data_base64.trim()).map_err(|_| Error::invalid("이미지 데이터가 올바르지 않습니다"))?;
    state.vault.add(&name, &kind, &bytes)
}

#[tauri::command(async)]
pub fn vault_add_from_file(state: S<'_>, name: String, kind: String, path: String) -> Result<VaultItem> {
    let p = lock(&state.allow)?.check_read(&path)?;
    state.vault.add(&name, &kind, &std::fs::read(p)?)
}

#[tauri::command(async)]
pub fn vault_rename(state: S<'_>, id: String, name: String) -> Result<VaultItem> {
    state.vault.rename(&id, &name)
}

#[tauri::command(async)]
pub fn vault_delete(state: S<'_>, id: String) -> Result<()> {
    state.vault.delete(&id)
}

#[tauri::command(async)]
pub fn vault_clear(state: S<'_>) -> Result<usize> {
    state.vault.clear()
}

#[tauri::command(async)]
pub fn vault_use(state: S<'_>, id: String) -> Result<ImageInfo> {
    let png = state.vault.png(&id)?;
    lock(&state.session)?.image_register(&png)
}

#[tauri::command(async)]
pub fn vault_status(state: S<'_>) -> Result<VaultStatus> {
    Ok(state.vault.status())
}

// ---------------------------------------------------------------- 보기·검색

#[tauri::command(async)]
pub fn page_text(state: S<'_>, doc_id: u32, page_id: u64) -> Result<PageText> {
    lock(&state.session)?.page_text(doc_id, page_id)
}

#[tauri::command(async)]
pub fn search_text(state: S<'_>, doc_id: u32, query: String, case_sensitive: Option<bool>) -> Result<SearchResult> {
    lock(&state.session)?.search_text(doc_id, &query, case_sensitive.unwrap_or(false))
}

#[tauri::command(async)]
pub fn get_toc(state: S<'_>, doc_id: u32) -> Result<Vec<TocItem>> {
    lock(&state.session)?.get_toc(doc_id)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextLayer {
    page_id: u64,
    has_text: bool,
}

#[tauri::command(async)]
pub fn scan_text_layers(state: S<'_>, doc_id: u32) -> Result<Vec<TextLayer>> {
    Ok(lock(&state.session)?.scan_text_layers(doc_id)?.into_iter().map(|(page_id, has_text)| TextLayer { page_id, has_text }).collect())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextExport {
    chars: usize,
    pages_without_text: usize,
}

#[tauri::command]
pub async fn doc_to_text(state: S<'_>, doc_id: u32, page_ids: Option<Vec<u64>>, path: String) -> Result<TextExport> {
    let p = lock(&state.allow)?.check_write(&path)?;
    let (txt, none) = lock(&state.session)?.doc_to_text(doc_id, page_ids.as_deref())?;
    std::fs::write(p, &txt)?;
    Ok(TextExport { chars: txt.chars().count(), pages_without_text: none })
}

// ---------------------------------------------------------------- 마스킹

#[tauri::command]
pub async fn mask_find_words(state: S<'_>, doc_id: u32, words: Vec<String>, case_sensitive: Option<bool>) -> Result<FindResult> {
    lock(&state.session)?.mask_find_words(doc_id, &words, case_sensitive.unwrap_or(false))
}

#[tauri::command]
pub async fn mask_find_pii(state: S<'_>, doc_id: u32, kinds: Vec<String>, page_ids: Option<Vec<u64>>) -> Result<FindResult> {
    lock(&state.session)?.mask_find_pii(doc_id, &kinds, page_ids.as_deref())
}

#[tauri::command(async)]
pub fn mask_apply(state: S<'_>, doc_id: u32, candidate_ids: Vec<u64>, color: Option<String>) -> Result<DocState> {
    lock(&state.session)?.mask_apply(doc_id, &candidate_ids, color.as_deref())
}

#[tauri::command(async)]
pub fn mask_clear_candidates(state: S<'_>, doc_id: u32) -> Result<()> {
    lock(&state.session)?.mask_clear_candidates(doc_id)
}

#[tauri::command]
pub async fn verify_saved(state: S<'_>, path: String, password: Option<String>) -> Result<VerifyReport> {
    let p = lock(&state.allow)?.check_read(&path)?;
    text::verify_pdf_file(&p, password.as_deref())
}

// ---------------------------------------------------------------- 저장·내보내기

#[tauri::command]
pub async fn save_document(app: AppHandle, state: S<'_>, doc_id: u32, path: String, options: Option<SaveOptions>, page_ids: Option<Vec<u64>>) -> Result<SaveResult> {
    let p = lock(&state.allow)?.check_write(&path)?;
    let mut opts = options.unwrap_or_default();
    check_stamp(&state, &mut opts)?;
    let app2 = app.clone();
    let progress = move |done: usize, total: usize| emit(&app2, "job-progress", serde_json::json!({"job": "save", "done": done, "total": total, "label": ""}));
    let r = {
        let s = lock(&state.session)?;
        s.save_document(doc_id, &p, &opts, page_ids.as_deref(), &progress)?
    };
    if page_ids.is_none() {
        lock(&state.session)?.mark_saved(doc_id);
    }
    Ok(r)
}

#[derive(Serialize)]
pub struct SplitPlanOut {
    pub parts: Vec<SplitPart>,
}

#[tauri::command]
pub async fn split_plan(state: S<'_>, doc_id: u32, spec: SplitSpec, options: Option<SaveOptions>) -> Result<SplitPlanOut> {
    let mut opts = options.unwrap_or_default();
    check_stamp(&state, &mut opts)?;
    Ok(SplitPlanOut { parts: lock(&state.session)?.split_plan(doc_id, &spec, &opts)? })
}

#[derive(Serialize)]
pub struct SplitSaveOut {
    pub files: Vec<SaveResult>,
}

#[tauri::command]
pub async fn split_save(app: AppHandle, state: S<'_>, doc_id: u32, spec: SplitSpec, dir: String, options: Option<SaveOptions>) -> Result<SplitSaveOut> {
    let d = lock(&state.allow)?.check_dir(&dir)?;
    let mut opts = options.unwrap_or_default();
    check_stamp(&state, &mut opts)?;
    let app2 = app.clone();
    let progress = move |done: usize, total: usize, label: &str| emit(&app2, "job-progress", serde_json::json!({"job": "split", "done": done, "total": total, "label": label}));
    let files = lock(&state.session)?.split_save(doc_id, &spec, &d, &opts, &progress)?;
    Ok(SplitSaveOut { files })
}

#[tauri::command]
pub async fn images_to_document(state: S<'_>, paths: Vec<String>, page_size: PaperSize, margin_pt: Option<f32>, name: String) -> Result<DocState> {
    let checked: Vec<PathBuf> = {
        let allow = lock(&state.allow)?;
        paths.iter().map(|p| allow.check_read(p)).collect::<Result<_>>()?
    };
    let doc = lock(&state.session)?.images_to_document(&checked, page_size, margin_pt.unwrap_or(0.0), &name)?;
    // 캡쳐가 넘긴 임시 그림은 읽었으면 지운다(화면 캡처에는 민감한 내용이 있을 수 있다)
    for p in checked.iter().zip(&paths).filter(|(_, raw)| crate::bridge::is_capture(std::path::Path::new(raw))) {
        let _ = std::fs::remove_file(p.0);
    }
    Ok(doc)
}

#[derive(Serialize)]
pub struct FilesOut {
    pub files: Vec<String>,
}

#[tauri::command]
pub async fn doc_to_images(state: S<'_>, doc_id: u32, page_ids: Option<Vec<u64>>, dir: String, format: String, dpi: Option<u32>) -> Result<FilesOut> {
    let d = lock(&state.allow)?.check_dir(&dir)?;
    let fmt = if format == "png" { modupdf_engine::render::Fmt::Png } else { modupdf_engine::render::Fmt::Jpg };
    let files = lock(&state.session)?.doc_to_images(doc_id, page_ids.as_deref(), &d, fmt, dpi.unwrap_or(150))?;
    Ok(FilesOut { files })
}

#[tauri::command]
pub async fn blank_detect(state: S<'_>, doc_id: u32, ink_threshold: Option<f32>) -> Result<Vec<u64>> {
    lock(&state.session)?.blank_detect(doc_id, ink_threshold.unwrap_or(0.0004))
}

#[tauri::command]
pub async fn nup_document(state: S<'_>, doc_id: u32, page_ids: Option<Vec<u64>>, cols: u8, rows: u8, page_size: PaperSize, landscape: bool, name: String) -> Result<DocState> {
    lock(&state.session)?.nup_document(doc_id, page_ids.as_deref(), cols, rows, page_size, landscape, &name)
}

#[tauri::command]
pub async fn inspect_hidden(state: S<'_>, doc_id: Option<u32>, path: Option<String>) -> Result<HiddenReport> {
    match (doc_id, path) {
        (Some(d), _) => lock(&state.session)?.inspect_hidden_doc(d),
        (None, Some(p)) => {
            let p = lock(&state.allow)?.check_read(&p)?;
            tools::inspect_hidden_bytes(std::fs::read(p)?, None)
        }
        _ => Err(Error::invalid("docId 또는 path가 필요합니다")),
    }
}

#[tauri::command]
pub async fn print_pages(app: AppHandle, state: S<'_>, doc_id: u32, _page_ids: Option<Vec<u64>>) -> Result<()> {
    lock(&state.session)?.doc(doc_id)?;
    // 인쇄는 WebView 인쇄 대화상자를 연다(UI가 인쇄 전용 레이아웃을 그려 둔 상태에서 호출). Windows 실기 확인 필요.
    app.get_webview_window("main").ok_or_else(|| Error::internal("창을 찾을 수 없습니다"))?.print().map_err(|e| Error::internal(format!("인쇄를 시작하지 못했습니다: {e}")))
}

// ---------------------------------------------------------------- OCR

#[tauri::command(async)]
pub fn ocr_engines() -> Vec<EngineStatus> {
    ocr::engine_status(&CodexCli::new())
}

#[tauri::command(async)]
pub fn ocr_set_api_key(state: S<'_>, api_key: String) -> Result<()> {
    let k = api_key.trim().to_string();
    if k.is_empty() {
        return Err(Error::invalid("API 키를 입력하세요"));
    }
    lock(&state.session)?.api_key = Some(k); // 메모리에만 보관. 디스크·로그에 쓰지 않는다.
    Ok(())
}

#[tauri::command(async)]
pub fn ocr_clear_api_key(state: S<'_>) -> Result<()> {
    state.wipe_secrets();
    Ok(())
}

#[tauri::command]
pub async fn ocr_plan(state: S<'_>, doc_id: u32, page_ids: Option<Vec<u64>>, config: OcrEngineConfig, dpi: Option<u32>) -> Result<OcrPlan> {
    lock(&state.session)?.ocr_plan(doc_id, page_ids.as_deref(), config, dpi)
}

#[tauri::command]
pub async fn ocr_run(app: AppHandle, state: S<'_>, plan_id: String, confirmed: bool) -> Result<OcrResult> {
    // 이미지를 만드는 동안만 잠그고, 외부 호출은 잠금 밖에서 한다(그동안 화면이 멈추지 않게)
    let job = lock(&state.session)?.ocr_prepare(&plan_id, confirmed)?;
    let pid = plan_id.clone();
    let app2 = app.clone();
    let progress = move |done: usize, total: usize| emit(&app2, "ocr-progress", serde_json::json!({"planId": pid, "done": done, "total": total}));
    let result = ocr::ocr_execute(job, &progress)?;
    lock(&state.session)?.ocr_store(result.clone());
    Ok(result)
}

#[tauri::command]
pub async fn ocr_save_text(state: S<'_>, result_id: String, path: String) -> Result<()> {
    let p = lock(&state.allow)?.check_write(&path)?;
    let t = lock(&state.session)?.ocr_text(&result_id)?;
    std::fs::write(p, t)?;
    Ok(())
}

#[tauri::command]
pub async fn ocr_save_searchable_pdf(state: S<'_>, result_id: String, doc_id: u32, path: String, dpi: Option<u32>) -> Result<SaveResult> {
    let p = lock(&state.allow)?.check_write(&path)?;
    let s = lock(&state.session)?;
    if s.is_open_source_path(&p) {
        return Err(Error::new("WOULD_OVERWRITE_SOURCE", "열려 있는 원본 파일에는 덮어쓸 수 없습니다"));
    }
    let bytes = s.ocr_searchable_pdf(&result_id, doc_id, dpi.unwrap_or(200))?;
    modupdf_engine::save::write_atomic(&p, &bytes)?;
    Ok(SaveResult { path: p.display().to_string(), pages: s.ocr_results.get(&result_id).map(|r| r.pages.len()).unwrap_or(0), bytes: bytes.len() as u64, original_bytes: None, mode: "searchable_image".into(), verify: None, warnings: vec![] })
}

#[tauri::command(async)]
pub fn ocr_apply(state: S<'_>, result_id: String, doc_id: u32) -> Result<modupdf_engine::ocr::OcrApplied> {
    lock(&state.session)?.ocr_apply(&result_id, doc_id)
}

#[tauri::command(async)]
pub fn ocr_discard(state: S<'_>, result_id: String) -> Result<()> {
    lock(&state.session)?.ocr_results.remove(&result_id);
    Ok(())
}

// ---------------------------------------------------------------- 설정·정보

#[tauri::command(async)]
pub fn settings_get(state: S<'_>) -> Result<Settings> {
    Ok(lock(&state.settings)?.clone())
}

#[tauri::command(async)]
pub fn settings_set(state: S<'_>, settings: Settings) -> Result<Settings> {
    let saved = match &state.settings_path {
        Some(p) => modupdf_engine::settings::save(p, &settings)?,
        None => settings.sanitize(),
    };
    *lock(&state.settings)? = saved.clone();
    Ok(saved)
}

#[derive(Serialize)]
pub struct AppInfo {
    pub version: String,
    pub os: String,
    pub pdfium: String,
    pub qpdf: Option<String>,
    pub repo: String,
    pub exe: Option<String>,
    /// "standard"(pypdf 포함) 또는 "lite"(미포함)
    pub edition: String,
}

/// 환경 점검: PDF 엔진·복구 도구·임시 폴더·데이터 폴더가 실제로 동작하는지 확인한다.
#[tauri::command(async)]
pub fn self_check(state: S<'_>) -> Vec<modupdf_engine::diag::CheckItem> {
    let dir = state.settings_path.as_ref().and_then(|p| p.parent().map(|d| d.to_path_buf()));
    let mut v = modupdf_engine::diag::self_check(dir.as_deref());
    v.extend(crate::updater::net_checks());
    v
}

#[tauri::command(async)]
pub fn app_info(app: AppHandle) -> AppInfo {
    AppInfo { version: app.package_info().version.to_string(), os: std::env::consts::OS.to_string(), pdfium: modupdf_engine::rt::pdfium_version(), qpdf: qpdf::version(), repo: crate::updater::release_repo().to_string(), exe: std::env::current_exe().ok().map(|p| p.display().to_string()), edition: if modupdf_engine::pyfix::lite_edition() { "lite" } else { "standard" }.into() }
}

// ---------------------------------------------------------------- 개발용 자가 점검(디버그 빌드에서만 동작)

#[derive(Serialize)]
pub struct SelfTest {
    pub enabled: bool,
    pub pdf: Option<String>,
    pub out: Option<String>,
}

/// 디버그 빌드에서 환경 변수 MODUPDF_SELFTEST_PDF / MODUPDF_SELFTEST_OUT 이 있으면 그 경로를 "사용자가 고른 것"으로 등록한다. 릴리스 빌드에서는 항상 꺼짐.
#[tauri::command(async)]
pub fn debug_selftest(state: S<'_>) -> Result<SelfTest> {
    if !cfg!(debug_assertions) {
        return Ok(SelfTest { enabled: false, pdf: None, out: None });
    }
    let pdf = std::env::var("MODUPDF_SELFTEST_PDF").ok();
    let out = std::env::var("MODUPDF_SELFTEST_OUT").ok();
    if pdf.is_none() {
        return Ok(SelfTest { enabled: false, pdf: None, out: None });
    }
    let mut a = lock(&state.allow)?;
    if let Some(p) = &pdf {
        a.allow_file(std::path::Path::new(p));
    }
    if let Some(o) = &out {
        a.allow_dir(std::path::Path::new(o));
    }
    Ok(SelfTest { enabled: true, pdf, out })
}

#[tauri::command(async)]
pub fn debug_report(app: AppHandle, report: String) {
    if cfg!(debug_assertions) {
        println!("SELFTEST-REPORT {report}");
        app.exit(0);
    }
}

/// 디버그 빌드 전용: 자동 시험이 쓸 경로를 "사용자가 고른 것"으로 등록한다.
#[tauri::command(async)]
pub fn debug_allow(state: S<'_>, files: Vec<String>, dirs: Vec<String>) -> Result<()> {
    if !cfg!(debug_assertions) || std::env::var("MODUPDF_E2E_JS").is_err() {
        return Err(Error::new("PATH_NOT_ALLOWED", "개발용 명령입니다"));
    }
    let mut a = lock(&state.allow)?;
    for f in files {
        a.allow_file(std::path::Path::new(&f));
    }
    for d in dirs {
        a.allow_dir(std::path::Path::new(&d));
    }
    Ok(())
}

/// 디버그 빌드 전용: 화면 캡처(ImageMagick import)를 MODUPDF_E2E_DIR/<name>.png 로 저장한다.
#[tauri::command]
pub async fn debug_shot(name: String) -> Result<()> {
    if !cfg!(debug_assertions) || std::env::var("MODUPDF_E2E_JS").is_err() {
        return Err(Error::new("PATH_NOT_ALLOWED", "개발용 명령입니다"));
    }
    let dir = std::env::var("MODUPDF_E2E_DIR").map_err(|_| Error::invalid("MODUPDF_E2E_DIR이 필요합니다"))?;
    let safe: String = name.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-').collect();
    // 화면 그리기를 막지 않도록 작업 스레드에서 잠깐 기다린 뒤 캡처한다
    tauri::async_runtime::spawn_blocking(move || {
        std::thread::sleep(std::time::Duration::from_millis(350));
        let st = std::process::Command::new("import").args(["-window", "root", &format!("{dir}/{safe}.png")]).status().map_err(|e| Error::internal(e.to_string()))?;
        if st.success() { Ok(()) } else { Err(Error::internal("화면 캡처 실패")) }
    })
    .await
    .map_err(|e| Error::internal(e.to_string()))?
}

/// 디버그 빌드 전용: 자동 시험 로그를 MODUPDF_E2E_DIR/log.txt에 한 줄 덧붙인다.
#[tauri::command(async)]
pub fn debug_log(msg: String) -> Result<()> {
    if !cfg!(debug_assertions) || std::env::var("MODUPDF_E2E_JS").is_err() {
        return Err(Error::new("PATH_NOT_ALLOWED", "개발용 명령입니다"));
    }
    let dir = std::env::var("MODUPDF_E2E_DIR").map_err(|_| Error::invalid("MODUPDF_E2E_DIR이 필요합니다"))?;
    use std::io::Write;
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(format!("{dir}/log.txt")).map_err(|e| Error::internal(e.to_string()))?;
    writeln!(f, "{msg}").map_err(|e| Error::internal(e.to_string()))
}

/// 디버그 빌드 전용: 자동 시험이 끝나면 앱을 닫는다.
#[tauri::command(async)]
pub fn debug_exit(app: AppHandle) -> Result<()> {
    if !cfg!(debug_assertions) || std::env::var("MODUPDF_E2E_JS").is_err() {
        return Err(Error::new("PATH_NOT_ALLOWED", "개발용 명령입니다"));
    }
    app.exit(0);
    Ok(())
}

// ---------------------------------------------------------------- 문서 관리·쪽 다루기 (0.2.0)

#[tauri::command(async)]
pub fn doc_info(state: S<'_>, doc_id: u32) -> Result<DocInfo> {
    lock(&state.session)?.doc_info(doc_id)
}

#[tauri::command(async)]
pub fn title_file_name(state: S<'_>, doc_id: u32) -> Result<Option<String>> {
    lock(&state.session)?.title_file_name(doc_id)
}

#[tauri::command(async)]
pub fn chapters(state: S<'_>, doc_id: u32, level: u32) -> Result<Vec<modupdf_engine::pagetools::Chapter>> {
    lock(&state.session)?.chapters(doc_id, level)
}

#[tauri::command(async)]
pub fn pages_split_regions(state: S<'_>, doc_id: u32, page_ids: Vec<u64>, cols: u8, rows: u8, rtl: bool) -> Result<InsertResult> {
    let (doc, new_page_ids) = lock(&state.session)?.pages_split_regions(doc_id, &page_ids, cols, rows, rtl)?;
    Ok(InsertResult { doc, new_page_ids, failed: vec![] })
}

#[tauri::command(async)]
pub fn resize_document(state: S<'_>, doc_id: u32, page_ids: Option<Vec<u64>>, spec: modupdf_engine::pagetools::ResizeSpec, name: String) -> Result<DocState> {
    lock(&state.session)?.resize_document(doc_id, page_ids.as_deref(), &spec, &name)
}

#[tauri::command(async)]
pub fn image_scan(state: S<'_>, doc_id: u32, page_ids: Option<Vec<u64>>, min_side: Option<u32>) -> Result<modupdf_engine::pagetools::ImageScan> {
    lock(&state.session)?.image_scan(doc_id, page_ids.as_deref(), min_side.unwrap_or(64))
}

#[tauri::command(async)]
pub fn extract_images(state: S<'_>, doc_id: u32, page_ids: Option<Vec<u64>>, dir: String, min_side: Option<u32>, format: String) -> Result<modupdf_engine::pagetools::ImagesOut> {
    let d = lock(&state.allow)?.check_dir(&dir)?;
    let fmt = if format == "jpg" { modupdf_engine::render::Fmt::Jpg } else { modupdf_engine::render::Fmt::Png };
    lock(&state.session)?.extract_images(doc_id, page_ids.as_deref(), &d, min_side.unwrap_or(64), fmt)
}

// ---------------------------------------------------------------- 비교·일괄 처리 (0.2.0)

#[tauri::command(async)]
pub fn compare_documents(state: S<'_>, a: u32, b: u32) -> Result<modupdf_engine::compare::CompareReport> {
    lock(&state.session)?.compare_documents(a, b)
}

#[tauri::command(async)]
pub fn compare_detail(state: S<'_>, a: u32, b: u32, page_a: Option<usize>, page_b: Option<usize>) -> Result<modupdf_engine::compare::CompareDetail> {
    lock(&state.session)?.compare_detail(a, b, page_a, page_b)
}

#[tauri::command]
pub async fn batch_run(app: AppHandle, state: S<'_>, paths: Vec<String>, dir: String, spec: modupdf_engine::batch::BatchSpec, passwords: Option<HashMap<String, String>>) -> Result<Vec<modupdf_engine::batch::BatchItem>> {
    let out = lock(&state.allow)?.check_dir(&dir)?;
    let mut spec = spec;
    check_stamp(&state, &mut spec.options)?;
    let mut checked = vec![];
    for p in &paths {
        checked.push(lock(&state.allow)?.check_read(p)?);
    }
    let pw: HashMap<String, String> = passwords.unwrap_or_default().into_iter().map(|(k, v)| (std::path::absolute(&k).map(|p| p.display().to_string()).unwrap_or(k), v)).collect();
    let app2 = app.clone();
    let progress = move |done: usize, total: usize, label: &str| emit(&app2, "job-progress", serde_json::json!({"job": "batch", "done": done, "total": total, "label": label}));
    let r = lock(&state.session)?.batch_run(&checked, &spec, &out, &pw, &progress);
    Ok(r)
}

// ---------------------------------------------------------------- Office·표

#[tauri::command(async)]
pub fn office_to_pdf(state: S<'_>, input: String, path: String) -> Result<()> {
    let (i, o) = {
        let allow = lock(&state.allow)?;
        (allow.check_read(&input)?, allow.check_write(&path)?)
    };
    office::to_pdf(&i, &o)
}

#[tauri::command(async)]
pub fn doc_to_docx(state: S<'_>, doc_id: u32, path: String) -> Result<()> {
    let out = lock(&state.allow)?.check_write(&path)?;
    // 화면에서 편집한 결과 그대로를 임시 PDF로 만들어 Word에 넘긴다(Office를 기다리는 동안 문서를 잠그지 않는다)
    let built = lock(&state.session)?.build_pdf(doc_id, &SaveOptions::default(), None, &|_, _| {})?;
    let tmp = qpdf::TempFile::with_ext("to-word", "pdf");
    tmp.write(&built.bytes)?;
    office::pdf_to_docx(tmp.path(), &out)
}

#[tauri::command(async)]
pub fn doc_to_pptx(state: S<'_>, doc_id: u32, path: String) -> Result<usize> {
    let out = lock(&state.allow)?.check_write(&path)?;
    let dir = qpdf::TempFile::new("to-ppt");
    std::fs::create_dir_all(dir.path())?;
    let r = (|| {
        let (files, sizes) = lock(&state.session)?.page_images(doc_id, dir.path())?;
        let first = *sizes.first().ok_or_else(|| Error::invalid("넣을 쪽이 없습니다"))?;
        office::images_to_pptx(&files, first, &sizes, &out)?;
        Ok(files.len())
    })();
    let _ = std::fs::remove_dir_all(dir.path());
    r
}

#[tauri::command(async)]
pub fn table_image(state: S<'_>, doc_id: u32, page_id: u64) -> Result<String> {
    use base64::Engine as _;
    let img = lock(&state.session)?.table_page_image(doc_id, page_id, 1100)?;
    let png = modupdf_engine::render::encode(&img, modupdf_engine::render::Fmt::Png, 90)?;
    Ok(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png)))
}

#[tauri::command(async)]
pub fn table_extract(state: S<'_>, doc_id: u32, page_ids: Vec<u64>, region: Rect, cols: Option<Vec<f32>>) -> Result<Vec<Table>> {
    lock(&state.session)?.extract_tables(doc_id, &page_ids, region, cols.as_deref())
}

#[tauri::command(async)]
pub fn table_save(state: S<'_>, tables: Vec<Table>, path: String) -> Result<()> {
    let out = lock(&state.allow)?.check_write(&path)?;
    // 화면에서 돌아온 값이므로 엑셀 범위를 벗어나지 않는지 확인한다
    if tables.iter().any(|t| t.cols.len() > 500 || t.cells.iter().any(|c| c.r + c.rs > t.n_rows || c.c + c.cs >= t.cols.len() || c.rs == 0 || c.cs == 0)) {
        return Err(Error::invalid("표 정보가 올바르지 않습니다"));
    }
    table::write_xlsx(&tables, &out)
}

#[tauri::command(async)]
pub fn pages_deskew(state: S<'_>, doc_id: u32, page_ids: Vec<u64>, angle: Option<f32>) -> Result<modupdf_engine::deskew::DeskewResult> {
    lock(&state.session)?.pages_deskew(doc_id, &page_ids, angle)
}
