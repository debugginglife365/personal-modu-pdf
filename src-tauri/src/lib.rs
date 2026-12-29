//! 모두의 PDF 앱(Tauri 2). 모든 처리는 이 PC 안에서만 한다.
mod commands;
mod scheme;
mod state;
mod updater;

use state::AppState;
use tauri::{DragDropEvent, Emitter, Manager, RunEvent, WindowEvent};

pub(crate) static STARTED: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();

pub fn run() {
    STARTED.get_or_init(std::time::Instant::now);
    std::thread::spawn(modupdf_engine::qpdf::sweep_stale_temp);
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(AppState::new())
        .register_uri_scheme_protocol("modupdf", scheme::handle)
        .setup(|app| {
            // 동봉한 pdfium·qpdf 위치(설치 폴더의 resources)
            if let Ok(res) = app.path().resource_dir() {
                #[cfg(target_os = "macos")]
                std::env::set_var("MODUPDF_FONT_DIR", res.join("fonts"));
                modupdf_engine::rt::set_search_dirs(vec![res.join("pdfium"), res.join("resources").join("pdfium")]);
                modupdf_engine::qpdf::set_search_dirs(vec![res.join("qpdf").join("bin"), res.join("qpdf"), res.join("resources").join("qpdf").join("bin")]);
                modupdf_engine::pyfix::set_search_dirs(vec![res.join("python"), res.join("resources").join("python")]);
                modupdf_engine::compat::set_search_dirs(vec![res.join("python"), res.join("resources").join("python")]);
            }
            // Mac의 qpdf는 Homebrew 것을 쓴다(GUI 앱의 PATH에는 없다)
            #[cfg(target_os = "macos")]
            if std::env::var_os("MODUPDF_QPDF").is_none() {
                std::env::set_var("MODUPDF_QPDF", "/opt/homebrew/bin/qpdf");
            }
            // 실행 인자·PDF 연결로 들어온 파일(사용자가 고른 것으로 본다)
            let st = app.state::<AppState>();
            let mut launched = vec![];
            for a in std::env::args().skip(1) {
                let p = std::path::PathBuf::from(&a);
                if p.is_file() && p.extension().map(|e| e.eq_ignore_ascii_case("pdf")).unwrap_or(false) {
                    st.allow.lock().unwrap().allow_file(&p);
                    launched.push(p.display().to_string());
                }
            }
            if !launched.is_empty() {
                // 화면이 준비되면 take_launch_paths로 가져간다(이벤트로 또 보내면 같은 파일이 두 번 열린다)
                // 화면이 뜨는 시간과 파일 읽는 시간이 더해지지 않게 지금부터 연다
                let paths: Vec<_> = launched.iter().filter_map(|p| st.allow.lock().unwrap().check_read(p).ok()).collect();
                let (app2, list) = (app.handle().clone(), paths.clone());
                let job = std::thread::spawn(move || {
                    let st = app2.state::<AppState>();
                    let mut session = st.session.lock().unwrap();
                    session.open_documents(&list, &Default::default())
                });
                *st.preopen.lock().unwrap() = Some(state::Preopen { paths, job });
                *st.launch_paths.lock().unwrap() = launched;
            }
            // 작은 화면(1366x768, 배율 125% 등)에서 창이 작업 영역보다 커져 아래 버튼이 잘리지 않도록 시작 크기를 화면에 맞춘다.
            if let Some(w) = app.get_webview_window("main") {
                let mon = w.current_monitor().ok().flatten().or_else(|| w.primary_monitor().ok().flatten());
                if let Some(m) = mon {
                    let wa = m.work_area();
                    let sf = m.scale_factor();
                    let (aw, ah) = (wa.size.width as f64 / sf, wa.size.height as f64 / sf);
                    let (tw, th) = ((aw - 24.0).clamp(640.0, 1280.0), (ah - 56.0).clamp(420.0, 820.0));
                    let _ = w.set_size(tauri::LogicalSize::new(tw, th));
                    let x = wa.position.x + ((wa.size.width as f64 - tw * sf) / 2.0).max(0.0) as i32;
                    let y = wa.position.y + ((wa.size.height as f64 - (th + 40.0) * sf) / 2.0).max(0.0) as i32;
                    let _ = w.set_position(tauri::PhysicalPosition::new(x, y));
                }
            }
            // 개발용 자동 시험(디버그 빌드에서만): MODUPDF_E2E_JS 파일을 화면에 실행한다. 릴리스 빌드에는 이 코드가 없다.
            #[cfg(debug_assertions)]
            if let Ok(f) = std::env::var("MODUPDF_E2E_JS") {
                if let (Ok(js), Some(w)) = (std::fs::read_to_string(&f), app.get_webview_window("main")) {
                    if let Some((sw, sh)) = std::env::var("MODUPDF_E2E_SIZE").ok().and_then(|v| v.split_once('x').map(|(a, b)| (a.to_string(), b.to_string()))) {
                        if let (Ok(a), Ok(b)) = (sw.parse::<f64>(), sh.parse::<f64>()) {
                            let _ = w.set_size(tauri::LogicalSize::new(a, b));
                            let _ = w.set_position(tauri::LogicalPosition::new(0.0, 0.0));
                        }
                    }
                    tauri::async_runtime::spawn(async move {
                        std::thread::sleep(std::time::Duration::from_millis(2000));
                        let _ = w.eval(&js);
                    });
                }
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::DragDrop(d) = event {
                let app = window.app_handle();
                match d {
                    DragDropEvent::Enter { .. } => {
                        let _ = app.emit("drag-hover", serde_json::json!({"over": true}));
                    }
                    DragDropEvent::Over { position } => {
                        let scale = window.scale_factor().unwrap_or(1.0);
                        let _ = app.emit("drag-over", serde_json::json!({"x": position.x / scale, "y": position.y / scale}));
                    }
                    DragDropEvent::Leave => {
                        let _ = app.emit("drag-hover", serde_json::json!({"over": false}));
                    }
                    DragDropEvent::Drop { paths, position } => {
                        let _ = app.emit("drag-hover", serde_json::json!({"over": false}));
                        let scale = window.scale_factor().unwrap_or(1.0);
                        let st = app.state::<AppState>();
                        let mut shown = vec![];
                        if let Ok(mut allow) = st.allow.lock() {
                            for p in paths {
                                // 끌어놓은 파일은 사용자가 고른 것. 폴더는 열지 않는다
                                if p.is_file() {
                                    allow.allow_file(p);
                                    shown.push(p.display().to_string());
                                }
                            }
                        }
                        let (x, y) = (position.x / scale, position.y / scale);
                        let _ = app.emit("files-dropped", serde_json::json!({"paths": shown, "x": x, "y": y}));
                    }
                    _ => {}
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::pick_open_files,
            commands::pick_save_path,
            commands::pick_folder,
            commands::take_launch_paths,
            commands::uptime_ms,
            commands::allow_recent,
            commands::open_documents,
            commands::list_documents,
            commands::get_document,
            commands::close_document,
            commands::pages_set_deleted,
            commands::pages_rotate,
            commands::pages_move,
            commands::pages_duplicate,
            commands::pages_reverse,
            commands::pages_insert_blank,
            commands::pages_insert_from_doc,
            commands::pages_insert_files,
            commands::pages_copy,
            commands::pages_paste,
            commands::pages_crop,
            commands::pages_adjust,
            commands::undo,
            commands::redo,
            commands::documents_merge,
            commands::image_register,
            commands::image_register_file,
            commands::image_prepare,
            commands::overlay_add,
            commands::overlay_update,
            commands::overlay_remove,
            commands::overlay_repeat,
            commands::overlay_clear,
            commands::overlay_get_images,
            commands::vault_list,
            commands::vault_add,
            commands::vault_add_from_file,
            commands::vault_rename,
            commands::vault_delete,
            commands::vault_clear,
            commands::vault_use,
            commands::vault_status,
            commands::page_text,
            commands::search_text,
            commands::get_toc,
            commands::scan_text_layers,
            commands::doc_to_text,
            commands::mask_find_words,
            commands::mask_find_pii,
            commands::mask_apply,
            commands::mask_clear_candidates,
            commands::verify_saved,
            commands::save_document,
            commands::split_plan,
            commands::split_save,
            commands::images_to_document,
            commands::doc_to_images,
            commands::office_to_pdf,
            commands::doc_to_docx,
            commands::doc_to_pptx,
            commands::table_image,
            commands::table_extract,
            commands::table_save,
            commands::pages_deskew,
            commands::blank_detect,
            commands::nup_document,
            commands::doc_info,
            commands::title_file_name,
            commands::chapters,
            commands::pages_split_regions,
            commands::resize_document,
            commands::image_scan,
            commands::extract_images,
            commands::compare_documents,
            commands::compare_detail,
            commands::batch_run,
            commands::inspect_hidden,
            commands::print_pages,
            commands::ocr_engines,
            commands::ocr_set_api_key,
            commands::ocr_clear_api_key,
            commands::ocr_plan,
            commands::ocr_run,
            commands::ocr_save_text,
            commands::ocr_save_searchable_pdf,
            commands::ocr_apply,
            commands::ocr_discard,
            commands::settings_get,
            commands::settings_set,
            commands::app_info,
            commands::self_check,
            commands::debug_selftest,
            commands::debug_report,
            commands::debug_allow,
            commands::debug_shot,
            commands::debug_log,
            commands::debug_exit,
            updater::update_check,
            updater::update_download,
            updater::update_install,
            updater::open_releases_page,
        ])
        .build(tauri::generate_context!())
        .expect("앱을 시작하지 못했습니다");
    app.run(|handle, event| {
        // Finder에서 더블클릭하거나 Dock에 끌어놓은 PDF
        #[cfg(target_os = "macos")]
        if let RunEvent::Opened { urls } = &event {
            let st = handle.state::<AppState>();
            let mut shown = vec![];
            for p in urls.iter().filter_map(|u| u.to_file_path().ok()) {
                if p.is_file() {
                    if let Ok(mut allow) = st.allow.lock() {
                        allow.allow_file(&p);
                    }
                    shown.push(p.display().to_string());
                }
            }
            // 화면이 아직이면 take_launch_paths로, 떠 있으면 이벤트로 연다
            if st.ui_ready.load(std::sync::atomic::Ordering::SeqCst) {
                let _ = handle.emit("files-dropped", serde_json::json!({"paths": shown, "x": 0, "y": 0}));
            } else if let Ok(mut l) = st.launch_paths.lock() {
                l.extend(shown);
            }
        }
        if let RunEvent::Exit = event {
            handle.state::<AppState>().wipe_secrets();
        }
    });
}
