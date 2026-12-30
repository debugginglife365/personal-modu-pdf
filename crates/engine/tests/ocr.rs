mod common;
use common::server::fake_server;
use common::*;
use modupdf_engine::net;
use modupdf_engine::ocr::*;
use modupdf_engine::testutil::*;
use modupdf_engine::types::*;
use modupdf_engine::*;

#[test]
fn local_address_detection() {
    for u in ["http://localhost:11434", "http://127.0.0.1:8080/v1", "http://[::1]:9000", "https://LOCALHOST", "http://127.5.5.5", "http://ollama.localhost:1"] {
        assert!(net::is_local_url(u), "{u}");
    }
    for u in ["http://192.168.0.5:11434", "http://10.0.0.2", "https://api.openai.com", "http://localhost@evil.com/", "http://127.0.0.1.evil.com", "http://mybox:11434", "ftp://x"] {
        assert!(!net::is_local_url(u), "{u}");
    }
    assert_eq!(net::host_of("http://user:pw@Example.com:8080/a?b").as_deref(), Some("example.com"));
}

fn scan_doc(s: &mut Session) -> DocState {
    open(s, "scan.pdf", scan_pdf(&[vec!["주민번호 900101-1234567"], vec!["둘째 쪽"]]))
}

#[test]
fn external_requires_confirmation_and_nothing_is_sent_before() {
    let srv = fake_server(200, r#"{"content":[{"type":"text","text":"인식된 글자"}]}"#);
    let mut s = Session::new();
    s.claude_base = srv.url.clone();
    let d = scan_doc(&mut s);
    // 키 없이 계획은 가능(아직 아무것도 안 보냄)
    let plan = s.ocr_plan(d.id, None, OcrEngineConfig::Claude { model: None }, None).unwrap();
    assert!(plan.external && plan.destination == "api.anthropic.com");
    assert!(plan.warnings.iter().any(|w| w.contains("유출")) && plan.warnings.iter().any(|w| w.contains("요금")));
    assert_eq!(plan.page_ids.len(), 2);
    s.api_key = Some("sk-test-KEY-123".into());
    let e = s.ocr_run(&plan.plan_id, false, &|_, _| {}).unwrap_err();
    assert_eq!(e.code, "CONFIRM_REQUIRED");
    assert_eq!(srv.reqs.lock().unwrap().len(), 0, "확인 전에는 아무것도 전송하면 안 됨");
    // 확인 후 실행
    let r = s.ocr_run(&plan.plan_id, true, &|_, _| {}).unwrap();
    assert_eq!(r.pages.len(), 2);
    assert_eq!(r.pages[0].text, "인식된 글자");
    let reqs = srv.reqs.lock().unwrap();
    assert_eq!(reqs.len(), 2);
    let q = &reqs[0];
    assert!(q.line.starts_with("POST /v1/messages"));
    assert_eq!(q.header("x-api-key"), Some("sk-test-KEY-123"));
    assert_eq!(q.header("anthropic-version"), Some("2023-06-01"));
    let j = q.json();
    assert_eq!(j["model"], "claude-sonnet-5-5");
    assert_eq!(j["messages"][0]["content"][0]["type"], "image");
    assert_eq!(j["messages"][0]["content"][0]["source"]["media_type"], "image/jpeg");
    // 결과 어디에도 API 키가 없다
    assert!(!serde_json::to_string(&r).unwrap().contains("sk-test"));
}

#[test]
fn claude_requires_key() {
    let mut s = Session::new();
    let d = scan_doc(&mut s);
    let plan = s.ocr_plan(d.id, None, OcrEngineConfig::Claude { model: None }, None).unwrap();
    assert_eq!(s.ocr_run(&plan.plan_id, true, &|_, _| {}).unwrap_err().code, "OCR_UNAVAILABLE");
}

#[test]
fn local_http_is_not_external_on_localhost_and_external_elsewhere() {
    let srv = fake_server(200, r#"{"choices":[{"message":{"content":"  로컬 모델 결과\n"}}]}"#);
    let mut s = Session::new();
    let d = scan_doc(&mut s);
    let cfg = OcrEngineConfig::LocalHttp { base_url: srv.url.clone(), model: "glm-ocr".into() };
    let plan = s.ocr_plan(d.id, Some(&[d.pages[0].id]), cfg, Some(150)).unwrap();
    assert!(!plan.external && plan.warnings.is_empty() && plan.destination == "이 PC");
    let r = s.ocr_run(&plan.plan_id, false, &|_, _| {}).unwrap();
    assert_eq!(r.pages[0].text, "로컬 모델 결과");
    let reqs = srv.reqs.lock().unwrap();
    assert!(reqs[0].line.starts_with("POST /v1/chat/completions"));
    let j = reqs[0].json();
    assert_eq!(j["model"], "glm-ocr");
    assert!(j["messages"][0]["content"][1]["image_url"]["url"].as_str().unwrap().starts_with("data:image/jpeg;base64,"));
    drop(reqs);
    // 다른 PC 주소는 외부 취급
    let cfg2 = OcrEngineConfig::LocalHttp { base_url: "http://192.168.0.77:11434".into(), model: "x".into() };
    let p2 = s.ocr_plan(d.id, None, cfg2, None).unwrap();
    assert!(p2.external && p2.destination.contains("192.168.0.77"));
    assert_eq!(s.ocr_run(&p2.plan_id, false, &|_, _| {}).unwrap_err().code, "CONFIRM_REQUIRED");
    // 잘못된 주소
    assert!(s.ocr_plan(d.id, None, OcrEngineConfig::LocalHttp { base_url: "file:///etc/passwd".into(), model: "x".into() }, None).is_err());
}

#[test]
fn server_errors_do_not_leak_key() {
    let srv = fake_server(401, r#"{"error":{"message":"invalid x-api-key"}}"#);
    let mut s = Session::new();
    s.claude_base = srv.url.clone();
    s.api_key = Some("sk-secret-999".into());
    let d = scan_doc(&mut s);
    let plan = s.ocr_plan(d.id, Some(&[d.pages[0].id]), OcrEngineConfig::Claude { model: None }, None).unwrap();
    let r = s.ocr_run(&plan.plan_id, true, &|_, _| {}).unwrap();
    assert_eq!(r.pages.len(), 0);
    assert_eq!(r.failures.len(), 1);
    assert!(r.failures[0].message.contains("401"));
    assert!(!serde_json::to_string(&r).unwrap().contains("sk-secret"));
}

#[test]
fn masked_content_is_not_sent() {
    // 가림상자를 넣은 쪽은 가려진 이미지가 전송된다
    let mut s = Session::new();
    let d = scan_doc(&mut s);
    s.overlay_add(d.id, d.pages[0].id, Overlay::Mask { id: 0, rect: Rect::new(0.0, 0.0, 1.0, 1.0), color: "#000000".into(), origin: MaskOrigin::Manual }).unwrap();
    let plan = s.ocr_plan(d.id, Some(&[d.pages[0].id]), OcrEngineConfig::Codex, Some(100)).unwrap();
    let job = s.ocr_prepare(&plan.plan_id, true).unwrap();
    let img = image::load_from_memory(&job.images[0].1).unwrap().to_luma8();
    let dark = img.pixels().filter(|p| p[0] < 30).count();
    assert!(dark as f32 > img.pixels().count() as f32 * 0.98, "전송 이미지는 전부 검어야 함");
}

#[cfg(unix)]
#[test]
fn codex_cli_with_fake_script() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tmpdir();
    let script = dir.path().join("fake-codex");
    // 이미지 경로 인자(-i 다음)가 존재하는지 확인하고, 프롬프트는 stdin으로 받는다
    std::fs::write(&script, "#!/bin/sh\nimg=\"\"\nwhile [ $# -gt 0 ]; do if [ \"$1\" = \"-i\" ]; then img=\"$2\"; shift; fi; shift; done\n[ -s \"$img\" ] || exit 3\ncat >/dev/null\necho '코덱스 인식 결과'\necho \"$img\" > \"$FAKE_CODEX_IMG\"\n").unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    let rec = dir.path().join("img-path.txt");
    std::env::set_var("FAKE_CODEX_IMG", &rec);
    let c = CodexCli { program: script.display().to_string() };
    assert!(c.find());
    let mut s = Session::new();
    let d = scan_doc(&mut s);
    let png = s.render_page(d.id, d.pages[0].id, &Default::default()).unwrap();
    let r = c.recognize(&png, 0, 0).unwrap();
    assert_eq!(r.text, "코덱스 인식 결과");
    // 임시 이미지는 끝나면 지워진다(문서 내용이 디스크에 남지 않음)
    let used = std::fs::read_to_string(&rec).unwrap();
    assert!(!std::path::Path::new(used.trim()).exists(), "임시 이미지가 남아 있음: {used}");
    // 없는 프로그램
    let bad = CodexCli { program: "no-such-codex-xyz".into() };
    assert!(!bad.find());
    assert_eq!(bad.recognize(&png, 0, 0).unwrap_err().code, "OCR_UNAVAILABLE");
}

#[test]
fn searchable_pdf_from_words_and_text_export() {
    let mut s = Session::new();
    let d = scan_doc(&mut s);
    let plan = s.ocr_plan(d.id, None, OcrEngineConfig::Windows { lang: None }, None).unwrap();
    assert!(!plan.external);
    // 가짜 엔진으로 결과를 만들어 저장 경로를 시험한다(Windows 엔진은 Windows에서만 실행됨)
    let job = s.ocr_prepare(&plan.plan_id, false).unwrap();
    let res = execute_with(&FakeEngine, job.result_id.clone(), &job.images, &|_, _| {}).unwrap();
    s.ocr_store(res.clone());
    assert_eq!(s.ocr_text(&res.result_id).unwrap(), "가짜 인식 결과\n\n가짜 인식 결과");
    let bytes = s.ocr_searchable_pdf(&res.result_id, d.id, 100).unwrap();
    let re = open(&mut s, "ocr.pdf", bytes.clone());
    assert_eq!(re.pages.len(), 2);
    let hit = s.search_text(re.id, "가짜", false).unwrap();
    assert_eq!(hit.hits.len(), 2, "{hit:?}");
    let r = hit.hits[0].rects[0];
    assert!((r.x - 0.1).abs() < 0.03 && (r.y - 0.1).abs() < 0.04, "단어 위치 {r:?}");
    // 화면의 글자 선택층: 다시 연 OCR 문서에서 단어와 위치가 나와야 한다
    let pt = s.page_text(re.id, re.pages[0].id).unwrap();
    eprintln!("PAGE_TEXT {pt:?}");
    assert!(pt.has_text_layer && !pt.words.is_empty(), "{pt:?}");
    // 보이지 않는 글자: 렌더 결과에 글자 픽셀이 추가되지 않는다(원본 스캔과 같다)
    let before = render_gray(&s, d.id, d.pages[0].id, 1.0, false);
    let after = render_gray(&s, re.id, re.pages[0].id, 1.0, false);
    let diff = before.pixels().zip(after.pixels()).filter(|(a, b)| (a[0] as i32 - b[0] as i32).abs() > 40).count();
    assert!((diff as f32) < before.pixels().count() as f32 * 0.01, "차이 {diff}");
    // 단어 없는 엔진(텍스트만)은 검색 가능 PDF를 만들 수 없다
    let r2 = OcrResult { result_id: "x".into(), engine: "claude".into(), pages: vec![OcrPageResult { page_id: d.pages[0].id, text: "t".into(), words: None }], failures: vec![] };
    s.ocr_store(r2);
    assert_eq!(s.ocr_searchable_pdf("x", d.id, 100).unwrap_err().code, "INVALID_ARG");
}

fn fake_ocr_result(s: &mut Session, doc: u32) -> OcrResult {
    let plan = s.ocr_plan(doc, None, OcrEngineConfig::Windows { lang: None }, None).unwrap();
    let job = s.ocr_prepare(&plan.plan_id, false).unwrap();
    let res = execute_with(&FakeEngine, job.result_id.clone(), &job.images, &|_, _| {}).unwrap();
    s.ocr_store(res.clone());
    res
}

fn normal_save(s: &Session, doc: u32) -> modupdf_engine::save::Built {
    let o = SaveOptions { mode: SaveMode::Normal, ..Default::default() };
    s.build_pdf(doc, &o, None, &|_, _| {}).unwrap()
}

#[test]
fn ocr_apply_gives_text_at_once_and_undo_removes_it() {
    let mut s = Session::new();
    let d = scan_doc(&mut s);
    let res = fake_ocr_result(&mut s, d.id);
    assert!(!s.page_text(d.id, d.pages[0].id).unwrap().has_text_layer);
    let a = s.ocr_apply(&res.result_id, d.id).unwrap();
    assert_eq!((a.applied, a.skipped), (2, 0));
    assert!(a.doc.can_undo);
    // 적용하자마자 글자 선택·검색이 된다
    let pt = s.page_text(d.id, d.pages[0].id).unwrap();
    assert!(pt.has_text_layer && pt.words.len() >= 2, "{pt:?}");
    assert_eq!(s.search_text(d.id, "가짜", false).unwrap().hits.len(), 2);
    assert!(s.scan_text_layers(d.id).unwrap().iter().all(|(_, has)| *has), "글자 층 없는 쪽 표시가 사라져야 한다");
    // 한 단계로 되돌린다
    s.undo(d.id).unwrap();
    assert!(!s.page_text(d.id, d.pages[0].id).unwrap().has_text_layer);
    // 단어 위치를 주지 않는 엔진 결과는 적용할 수 없다
    s.ocr_store(OcrResult { result_id: "x".into(), engine: "claude".into(), pages: vec![OcrPageResult { page_id: d.pages[0].id, text: "t".into(), words: None }], failures: vec![] });
    assert_eq!(s.ocr_apply("x", d.id).unwrap_err().code, "INVALID_ARG");
}

#[test]
fn ocr_apply_save_keeps_pages_and_places_text_after_rotate_and_crop() {
    let mut s = Session::new();
    let d = scan_doc(&mut s);
    let res = fake_ocr_result(&mut s, d.id);
    s.ocr_apply(&res.result_id, d.id).unwrap();
    // 회전 없는 저장: 글자 층이 얹히고 원본 쪽 그대로(이미지로 다시 만들지 않음)
    let b = normal_save(&s, d.id);
    assert_eq!(b.mode, "normal");
    let re = open(&mut s, "applied.pdf", b.bytes.clone());
    assert_eq!(re.pages.len(), 2);
    let hit = s.search_text(re.id, "가짜", false).unwrap();
    assert_eq!(hit.hits.len(), 2, "{hit:?}");
    let r = hit.hits[0].rects[0];
    assert!((r.x - 0.1).abs() < 0.03 && (r.y - 0.1).abs() < 0.04, "회전 없음 {r:?}");
    let before = render_gray(&s, d.id, d.pages[0].id, 1.0, false);
    let after = render_gray(&s, re.id, re.pages[0].id, 1.0, false);
    let diff = before.pixels().zip(after.pixels()).filter(|(a, b)| (a[0] as i32 - b[0] as i32).abs() > 40).count();
    assert!((diff as f32) < before.pixels().count() as f32 * 0.01, "글자 층이 화면에 보이면 안 된다: {diff}");
    // 적용한 뒤에 회전·자르기를 해도 글자는 보이는 쪽 위치에 맞게 나온다
    let pid = d.pages[0].id;
    s.pages_rotate(d.id, &[pid], 90).unwrap();
    s.pages_crop(d.id, &[pid], Some(Margins { l: 0.05, t: 0.02, r: 0.1, b: 0.03 })).unwrap();
    let page = s.state(d.id).unwrap().pages.into_iter().find(|p| p.id == pid).unwrap();
    let w0 = page.ocr.as_ref().unwrap()[0].clone();
    let want = modupdf_engine::render::page_to_display(&page, &w0.rect);
    let b2 = normal_save(&s, d.id);
    let re2 = open(&mut s, "applied-rot.pdf", b2.bytes);
    let hit2 = s.search_text(re2.id, &w0.t, false).unwrap();
    let got = hit2.hits.iter().find(|h| h.page_id == re2.pages[0].id).expect("첫 쪽에서 찾아야 함").rects[0];
    assert!((got.x - want.x).abs() < 0.03 && (got.y - want.y).abs() < 0.03 && (got.w - want.w).abs() < 0.04, "회전·자르기 뒤 위치 want {want:?} got {got:?}");
}

#[test]
fn ocr_text_is_not_added_on_masked_pages() {
    let mut s = Session::new();
    let d = scan_doc(&mut s);
    let res = fake_ocr_result(&mut s, d.id);
    s.ocr_apply(&res.result_id, d.id).unwrap();
    let m: Overlay = serde_json::from_str(r#"{"type":"mask","rect":{"x":0.1,"y":0.1,"w":0.3,"h":0.1}}"#).unwrap();
    s.overlay_add(d.id, d.pages[1].id, m).unwrap();
    // 가림상자가 있으면 안전 방식(이미지)으로 저장된다. 가린 쪽에는 글자 층이 없고 다른 쪽에는 있다
    let b = s.build_pdf(d.id, &SaveOptions::default(), None, &|_, _| {}).unwrap();
    assert_eq!(b.mode, "safe_image");
    assert!(b.warnings.iter().any(|w| w.contains("가림상자")), "{:?}", b.warnings);
    let re = open(&mut s, "masked.pdf", b.bytes);
    let hits = s.search_text(re.id, "가짜", false).unwrap().hits;
    assert!(hits.iter().any(|h| h.page_id == re.pages[0].id), "가리지 않은 쪽에는 글자 층이 있어야 함");
    assert!(!hits.iter().any(|h| h.page_id == re.pages[1].id), "가린 쪽에는 글자가 없어야 함");
}

#[cfg(not(any(windows, target_os = "linux")))]
#[test]
fn windows_engine_unavailable_on_linux() {
    let mut s = Session::new();
    let d = scan_doc(&mut s);
    let plan = s.ocr_plan(d.id, None, OcrEngineConfig::Windows { lang: None }, None).unwrap();
    assert_eq!(s.ocr_run(&plan.plan_id, false, &|_, _| {}).unwrap_err().code, "OCR_UNAVAILABLE");
    let st = engine_status(&CodexCli { program: "no-such-codex-xyz".into() });
    assert_eq!(st.len(), 4);
    assert!(!st[0].available && st[3].engine == "codex" && !st[3].available);
}
