//! OCR: 엔진 4종(Windows 내장 / 로컬 모델 / Claude API / Codex CLI), 계획 → 확인 → 실행 2단계.
//! 외부로 나가는 엔진(로컬이 아닌 주소, Claude, Codex)은 `confirmed=true` 없이는 아무것도 보내지 않는다.
use crate::error::{Error, Result};
use crate::imagepdf::{write_image_pdf, ImgPage, TextWord};
use crate::net;
use crate::qpdf::TempFile;
use crate::render::{encode, Fmt, RenderOpts};
use crate::session::Session;
use crate::types::*;
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use std::time::Duration;

pub const PROMPT: &str = "Transcribe all text in this image exactly as written, in reading order. Output only the transcribed text. Do not add commentary, translation, or markdown. Keep Korean text as Korean. Separate table cells with a tab.";
pub const DEFAULT_CLAUDE_MODEL: &str = "claude-sonnet-5-5";
pub const CLAUDE_BASE: &str = "https://api.anthropic.com";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "engine", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum OcrEngineConfig {
    Windows { lang: Option<String> },
    LocalHttp { base_url: String, model: String },
    Claude { model: Option<String> },
    Codex,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrPlan {
    pub plan_id: String,
    pub engine: String,
    pub external: bool,
    pub destination: String,
    pub page_ids: Vec<u64>,
    pub total_pixels: u64,
    pub estimated_image_bytes: u64,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct StoredPlan {
    pub plan: OcrPlan,
    pub config: OcrEngineConfig,
    pub doc: u32,
    pub dpi: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrPageResult {
    pub page_id: u64,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub words: Option<Vec<Word>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrFailure {
    pub page_id: u64,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrResult {
    pub result_id: String,
    pub engine: String,
    pub pages: Vec<OcrPageResult>,
    pub failures: Vec<OcrFailure>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineStatus {
    pub engine: String,
    pub available: bool,
    pub external: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// 실행에 필요한 것을 모두 담은 작업(세션 잠금 밖에서 실행하려고 분리)
pub struct OcrJob {
    pub result_id: String,
    pub config: OcrEngineConfig,
    pub api_key: Option<String>,
    pub claude_base: String,
    /// (쪽 id, JPEG 바이트)
    pub images: Vec<(u64, Vec<u8>)>,
}

#[derive(Debug, Clone)]
pub struct Recognized {
    pub text: String,
    /// 정규화 단어 상자(0~1, 이미지 왼쪽 위 원점)
    pub words: Option<Vec<Word>>,
}

pub trait OcrEngine {
    fn name(&self) -> &'static str;
    fn recognize(&self, jpeg: &[u8], w: u32, h: u32) -> Result<Recognized>;
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(10)).timeout_read(Duration::from_secs(300)).timeout_write(Duration::from_secs(60)).build()
}

fn http_err(e: ureq::Error, what: &str) -> Error {
    match e {
        ureq::Error::Status(code, resp) => {
            // 본문은 요청 내용을 되풀이할 수 있어 일부만, 키는 절대 포함하지 않는다
            let body = resp.into_string().unwrap_or_default();
            let short: String = body.chars().take(200).collect();
            Error::new("NETWORK", format!("{what} 요청이 거절되었습니다 (HTTP {code})")).with_detail(short)
        }
        ureq::Error::Transport(t) => Error::new("NETWORK", format!("{what}에 연결하지 못했습니다: {}", t.kind())),
    }
}

pub struct LocalHttp {
    pub base_url: String,
    pub model: String,
}
impl OcrEngine for LocalHttp {
    fn name(&self) -> &'static str {
        "local_http"
    }
    fn recognize(&self, jpeg: &[u8], _w: u32, _h: u32) -> Result<Recognized> {
        let b64 = base64::engine::general_purpose::STANDARD.encode(jpeg);
        let url = format!("{}/v1/chat/completions", self.base_url.trim_end_matches('/'));
        let body = serde_json::json!({
            "model": self.model,
            "temperature": 0,
            "stream": false,
            "messages": [{"role": "user", "content": [
                {"type": "text", "text": PROMPT},
                {"type": "image_url", "image_url": {"url": format!("data:image/jpeg;base64,{b64}")}}
            ]}]
        });
        let resp = agent().post(&url).send_json(body).map_err(|e| http_err(e, "로컬 모델"))?;
        let v: serde_json::Value = resp.into_json().map_err(|_| Error::new("NETWORK", "로컬 모델 응답을 읽지 못했습니다"))?;
        let c = &v["choices"][0]["message"]["content"];
        let text = match c {
            serde_json::Value::String(s) => s.clone(),
            serde_json::Value::Array(a) => a.iter().filter_map(|p| p["text"].as_str()).collect::<Vec<_>>().join("\n"),
            _ => return Err(Error::new("NETWORK", "로컬 모델 응답 형식이 올바르지 않습니다")),
        };
        Ok(Recognized { text: text.trim().to_string(), words: None })
    }
}

pub struct ClaudeApi {
    pub base: String,
    pub api_key: String,
    pub model: String,
}
impl OcrEngine for ClaudeApi {
    fn name(&self) -> &'static str {
        "claude"
    }
    fn recognize(&self, jpeg: &[u8], _w: u32, _h: u32) -> Result<Recognized> {
        let b64 = base64::engine::general_purpose::STANDARD.encode(jpeg);
        let url = format!("{}/v1/messages", self.base.trim_end_matches('/'));
        let body = serde_json::json!({
            "model": self.model,
            "max_tokens": 4096,
            "messages": [{"role": "user", "content": [
                {"type": "image", "source": {"type": "base64", "media_type": "image/jpeg", "data": b64}},
                {"type": "text", "text": PROMPT}
            ]}]
        });
        let resp = agent()
            .post(&url)
            .set("x-api-key", &self.api_key)
            .set("anthropic-version", "2023-06-01")
            .set("content-type", "application/json")
            .send_json(body)
            .map_err(|e| http_err(e, "Claude API"))?;
        let v: serde_json::Value = resp.into_json().map_err(|_| Error::new("NETWORK", "Claude 응답을 읽지 못했습니다"))?;
        let text = v["content"].as_array().map(|a| a.iter().filter(|p| p["type"] == "text").filter_map(|p| p["text"].as_str()).collect::<Vec<_>>().join("\n")).unwrap_or_default();
        if text.is_empty() {
            return Err(Error::new("NETWORK", "Claude 응답에 글자가 없습니다"));
        }
        Ok(Recognized { text: text.trim().to_string(), words: None })
    }
}

pub struct CodexCli {
    pub program: String,
}
impl CodexCli {
    pub fn new() -> Self {
        CodexCli { program: std::env::var("MODUPDF_CODEX").unwrap_or_else(|_| "codex".into()) }
    }
    pub fn find(&self) -> bool {
        let names: Vec<String> = if cfg!(windows) { vec![format!("{}.cmd", self.program), format!("{}.exe", self.program), format!("{}.bat", self.program)] } else { vec![self.program.clone()] };
        if std::path::Path::new(&self.program).is_file() {
            return true;
        }
        if let Some(paths) = std::env::var_os("PATH") {
            for d in std::env::split_paths(&paths) {
                for n in &names {
                    if d.join(n).is_file() {
                        return true;
                    }
                }
            }
        }
        false
    }
}
impl Default for CodexCli {
    fn default() -> Self {
        Self::new()
    }
}
impl OcrEngine for CodexCli {
    fn name(&self) -> &'static str {
        "codex"
    }
    fn recognize(&self, jpeg: &[u8], _w: u32, _h: u32) -> Result<Recognized> {
        use std::io::Write;
        use std::process::{Command, Stdio};
        // 이미지는 앱 임시 폴더에 잠깐 만들고 끝나면 바로 지운다(TempFile Drop)
        let img = TempFile::with_ext("codex", "jpg");
        img.write(jpeg)?;
        let mut cmd;
        if cfg!(windows) {
            cmd = Command::new("cmd.exe");
            cmd.args(["/C", &self.program]);
        } else {
            cmd = Command::new(&self.program);
        }
        cmd.args(["exec", "--skip-git-repo-check", "-s", "read-only", "-i"]).arg(img.path()).arg("-");
        cmd.current_dir(std::env::temp_dir()).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let mut child = cmd.spawn().map_err(|_| Error::new("OCR_UNAVAILABLE", "Codex CLI(codex)를 실행할 수 없습니다. 설치하고 로그인했는지 확인하세요."))?;
        if let Some(mut si) = child.stdin.take() {
            let _ = si.write_all(PROMPT.as_bytes());
        }
        let out = child.wait_with_output().map_err(Error::io)?;
        if !out.status.success() {
            let err: String = String::from_utf8_lossy(&out.stderr).chars().take(200).collect();
            return Err(Error::new("OCR_UNAVAILABLE", "Codex 실행이 실패했습니다. 로그인 상태와 이미지 입력 지원 여부를 확인하세요.").with_detail(err));
        }
        let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if text.is_empty() {
            return Err(Error::new("OCR_UNAVAILABLE", "Codex가 글자를 돌려주지 않았습니다"));
        }
        Ok(Recognized { text, words: None })
    }
}

/// 시험용: 정해진 단어를 돌려준다
pub struct FakeEngine;
impl OcrEngine for FakeEngine {
    fn name(&self) -> &'static str {
        "fake"
    }
    fn recognize(&self, _j: &[u8], _w: u32, _h: u32) -> Result<Recognized> {
        Ok(Recognized { text: "가짜 인식 결과".into(), words: Some(vec![Word { t: "가짜".into(), rect: Rect::new(0.1, 0.1, 0.2, 0.05) }, Word { t: "인식".into(), rect: Rect::new(0.35, 0.1, 0.2, 0.05) }]) })
    }
}

#[cfg(windows)]
pub use crate::winocr::WindowsOcr;

pub fn engine_status(codex: &CodexCli) -> Vec<EngineStatus> {
    let mut v = vec![];
    #[cfg(windows)]
    {
        match crate::winocr::WindowsOcr::probe("ko") {
            Ok(()) => v.push(EngineStatus { engine: "windows".into(), available: true, external: false, reason: None }),
            Err(e) => v.push(EngineStatus { engine: "windows".into(), available: false, external: false, reason: Some(e.message) }),
        }
    }
    #[cfg(target_os = "linux")]
    {
        let r = crate::linux::TesseractOcr::probe("ko");
        v.push(EngineStatus { engine: "windows".into(), available: r.is_ok(), external: false, reason: r.err().map(|e| e.message) });
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    v.push(EngineStatus { engine: "windows".into(), available: false, external: false, reason: Some("Windows에서만 쓸 수 있습니다".into()) });
    v.push(EngineStatus { engine: "local_http".into(), available: true, external: false, reason: Some("주소가 이 PC(localhost)가 아니면 외부 전송으로 취급합니다".into()) });
    v.push(EngineStatus { engine: "claude".into(), available: true, external: true, reason: Some("API 키가 필요합니다. 문서 이미지가 Anthropic으로 전송됩니다".into()) });
    let has = codex.find();
    v.push(EngineStatus { engine: "codex".into(), available: has, external: true, reason: if has { None } else { Some("PATH에서 codex를 찾지 못했습니다".into()) } });
    v
}

fn warnings_for(external: bool, dest: &str, kind: &str) -> Vec<String> {
    if !external {
        return vec![];
    }
    let mut w = vec![
        format!("선택한 쪽의 이미지가 이 PC 밖({dest})으로 전송됩니다."),
        "요금이 들거나 구독 사용 한도가 줄어들 수 있고, 주민등록번호·계좌·고객정보 같은 중요정보가 외부로 나가 유출될 수 있습니다.".into(),
        "가림상자를 이미 넣은 쪽은 가려진 채로 전송됩니다. 먼저 마스킹한 뒤 보내는 것을 권합니다.".into(),
        "업무 문서는 회사 보안 규정을 먼저 확인하세요.".into(),
    ];
    match kind {
        "claude" => w.push("Claude는 사용자의 API 키로 호출하며 사용량만큼 요금이 청구됩니다.".into()),
        "codex" => w.push("Codex CLI는 로그인된 계정의 구독 사용 한도를 쓰며 이미지는 OpenAI 서버로 전송될 수 있습니다.".into()),
        "local_http" => w.push("입력한 모델 주소는 이 PC가 아닙니다. 주소의 서버 운영자에게 문서 이미지가 전달됩니다.".into()),
        _ => {}
    }
    w
}

impl Session {
    /// 1단계: 어디로 무엇을 보낼지 계산만 한다. 아무것도 보내지 않는다.
    pub fn ocr_plan(&mut self, doc: u32, ids: Option<&[u64]>, config: OcrEngineConfig, dpi: Option<u32>) -> Result<OcrPlan> {
        let dpi = dpi.unwrap_or(200).clamp(100, 400);
        let pages = self.pages_for_save(doc, ids)?;
        let (engine, external, destination) = match &config {
            OcrEngineConfig::Windows { .. } => ("windows", false, "이 PC".to_string()),
            OcrEngineConfig::LocalHttp { base_url, model } => {
                if !net::is_http_url(base_url) {
                    return Err(Error::invalid("모델 주소는 http:// 또는 https:// 로 시작해야 합니다"));
                }
                if model.trim().is_empty() {
                    return Err(Error::invalid("모델 이름을 입력하세요"));
                }
                let local = net::is_local_url(base_url);
                ("local_http", !local, if local { "이 PC".to_string() } else { base_url.trim_end_matches('/').to_string() })
            }
            OcrEngineConfig::Claude { .. } => ("claude", true, "api.anthropic.com".to_string()),
            OcrEngineConfig::Codex => ("codex", true, "Codex CLI (OpenAI 서버로 전송될 수 있음)".to_string()),
        };
        let mut total_pixels = 0u64;
        for p in &pages {
            let (w, h) = crate::render::display_size(p);
            let s = dpi as f64 / 72.0;
            total_pixels += (w as f64 * s * h as f64 * s) as u64;
        }
        let plan_id = format!("plan-{}", self.new_id());
        let plan = OcrPlan {
            plan_id: plan_id.clone(),
            engine: engine.into(),
            external,
            destination: destination.clone(),
            page_ids: pages.iter().map(|p| p.id).collect(),
            total_pixels,
            estimated_image_bytes: total_pixels / 8, // JPEG 90 대략 1/8 (미리보기용 추정)
            warnings: warnings_for(external, &destination, engine),
        };
        self.ocr_plans.insert(plan_id, StoredPlan { plan: plan.clone(), config, doc, dpi });
        Ok(plan)
    }

    /// 2단계 준비: 확인을 검사하고 이미지를 만든다(가림상자·워터마크 등 오버레이 반영).
    pub fn ocr_prepare(&mut self, plan_id: &str, confirmed: bool) -> Result<OcrJob> {
        let sp = self.ocr_plans.get(plan_id).cloned().ok_or_else(|| Error::invalid("알 수 없는 OCR 계획입니다. 계획부터 다시 만드세요."))?;
        if sp.plan.external && !confirmed {
            return Err(Error::new("CONFIRM_REQUIRED", "문서 내용이 외부로 전송됩니다. 경고를 확인하고 동의해야 실행할 수 있습니다."));
        }
        if let OcrEngineConfig::Claude { .. } = sp.config {
            if self.api_key.as_deref().unwrap_or("").is_empty() {
                return Err(Error::new("OCR_UNAVAILABLE", "Claude API 키를 먼저 입력하세요(이 앱은 키를 저장하지 않습니다)."));
            }
        }
        let mut images = vec![];
        let d = self.doc(sp.doc)?;
        let pages: Vec<Page> = sp.plan.page_ids.iter().filter_map(|id| d.pages.iter().find(|p| p.id == *id).cloned()).collect();
        for p in &pages {
            let img = self.render_entry(p, &RenderOpts { width_px: None, scale: Some(sp.dpi as f32 / 72.0), fmt: Fmt::Jpg, quality: 90, overlays: true })?;
            images.push((p.id, encode(&img, Fmt::Jpg, 90)?));
        }
        let rid = format!("ocr-{}", self.new_id());
        Ok(OcrJob { result_id: rid, config: sp.config, api_key: self.api_key.clone(), claude_base: self.claude_base.clone(), images })
    }

    pub fn ocr_store(&mut self, r: OcrResult) {
        self.ocr_results.insert(r.result_id.clone(), r);
    }

    /// 한 번에 실행(시험·단순 호출용). 어댑터는 prepare → execute(잠금 밖) → store 순서로 쓴다.
    pub fn ocr_run(&mut self, plan_id: &str, confirmed: bool, progress: &dyn Fn(usize, usize)) -> Result<OcrResult> {
        let job = self.ocr_prepare(plan_id, confirmed)?;
        let r = ocr_execute(job, progress)?;
        self.ocr_store(r.clone());
        Ok(r)
    }

    pub fn ocr_text(&self, result_id: &str) -> Result<String> {
        let r = self.ocr_results.get(result_id).ok_or_else(|| Error::invalid("OCR 결과가 없습니다"))?;
        Ok(r.pages.iter().map(|p| p.text.trim_end().to_string()).collect::<Vec<_>>().join("\n\n"))
    }

    /// OCR 결과를 열려 있는 문서에 적용한다: 원본 쪽은 그대로 두고, 저장할 때 보이지 않는 글자 층만 얹는다.
    /// 이미 글자가 있는 쪽은 건너뛴다. 한 단계로 되돌릴 수 있다.
    pub fn ocr_apply(&mut self, result_id: &str, doc: u32) -> Result<OcrApplied> {
        let res = self.ocr_results.get(result_id).ok_or_else(|| Error::invalid("OCR 결과가 없습니다"))?.clone();
        if res.pages.iter().all(|p| p.words.as_ref().map_or(true, |w| w.is_empty())) {
            return Err(Error::invalid("이 엔진은 단어 위치를 주지 않아 문서에 적용할 수 없습니다. 텍스트로 저장하세요."));
        }
        let mut todo: Vec<(u64, Vec<Word>)> = vec![];
        let mut skipped = 0;
        for rp in &res.pages {
            let Some(words) = rp.words.as_ref().filter(|w| !w.is_empty()) else { continue };
            let page = self.find_page(doc, rp.page_id)?.clone();
            if self.base_chars(&page)?.map_or(false, |c| c.has_text()) {
                skipped += 1;
                continue;
            }
            todo.push((rp.page_id, words.clone()));
        }
        if todo.is_empty() {
            return Err(Error::invalid("적용할 쪽이 없습니다. 인식한 쪽에 이미 글자가 있습니다."));
        }
        let applied = todo.len();
        self.edit(doc, |pages| {
            for (pid, words) in &todo {
                let p = pages.iter_mut().find(|p| p.id == *pid).ok_or_else(|| Error::no_page(*pid))?;
                let conv: Vec<Word> = words.iter().map(|w| Word { t: w.t.clone(), rect: crate::render::display_to_page(p, &w.rect) }).collect();
                p.ocr = Some(conv);
            }
            Ok(())
        })?;
        Ok(OcrApplied { doc: self.state(doc)?, applied, skipped })
    }

    /// 단어 상자가 있는 결과로 "검색 가능한 PDF"를 만든다: 쪽을 이미지로 다시 그리고 보이지 않는 글자층을 얹는다.
    pub fn ocr_searchable_pdf(&self, result_id: &str, doc: u32, dpi: u32) -> Result<Vec<u8>> {
        let r = self.ocr_results.get(result_id).ok_or_else(|| Error::invalid("OCR 결과가 없습니다"))?;
        if r.pages.iter().all(|p| p.words.is_none()) {
            return Err(Error::invalid("이 엔진은 단어 위치를 주지 않아 검색 가능한 PDF를 만들 수 없습니다. 텍스트로 저장하세요."));
        }
        let dpi = dpi.clamp(72, 400);
        let mut out = vec![];
        for rp in &r.pages {
            let page = self.find_page(doc, rp.page_id)?.clone();
            let img = self.render_entry(&page, &RenderOpts { width_px: None, scale: Some(dpi as f32 / 72.0), fmt: Fmt::Jpg, quality: 85, overlays: true })?;
            let (w_pt, h_pt) = crate::render::display_size(&page);
            let jpeg = encode(&img, Fmt::Jpg, 85)?;
            let words = rp.words.clone().unwrap_or_default().into_iter().map(|w| TextWord { text: w.t, rect: w.rect }).collect();
            out.push(ImgPage { jpeg, w_px: img.width(), h_px: img.height(), gray: false, w_pt, h_pt, words, place: None });
        }
        Ok(write_image_pdf(&out))
    }
}

/// 문서에 적용한 OCR 단어를 현재 화면 좌표(회전·자르기 반영)로 돌려준다. 자르기로 밖에 나간 단어는 뺀다.
pub fn display_words(p: &Page) -> Vec<TextWord> {
    let Some(ws) = &p.ocr else { return vec![] };
    ws.iter()
        .filter_map(|w| {
            let r = crate::render::page_to_display(p, &w.rect);
            let (cx, cy) = r.center();
            if (0.0..=1.0).contains(&cx) && (0.0..=1.0).contains(&cy) {
                Some(TextWord { text: w.t.clone(), rect: r })
            } else {
                None
            }
        })
        .collect()
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrApplied {
    pub doc: DocState,
    pub applied: usize,
    pub skipped: usize,
}

/// 세션 잠금 없이 엔진을 호출한다. 한 쪽이 실패해도 나머지는 계속한다.
pub fn ocr_execute(job: OcrJob, progress: &dyn Fn(usize, usize)) -> Result<OcrResult> {
    let engine: Box<dyn OcrEngine> = match &job.config {
        #[cfg(windows)]
        OcrEngineConfig::Windows { lang } => Box::new(crate::winocr::WindowsOcr::new(lang.clone().unwrap_or_else(|| "ko".into()))?),
        #[cfg(target_os = "linux")]
        OcrEngineConfig::Windows { lang } => Box::new(crate::linux::TesseractOcr::new(lang.as_deref().unwrap_or("ko"))?),
        #[cfg(not(any(windows, target_os = "linux")))]
        OcrEngineConfig::Windows { .. } => return Err(Error::new("OCR_UNAVAILABLE", "Windows 내장 OCR은 Windows에서만 쓸 수 있습니다")),
        OcrEngineConfig::LocalHttp { base_url, model } => Box::new(LocalHttp { base_url: base_url.clone(), model: model.clone() }),
        OcrEngineConfig::Claude { model } => Box::new(ClaudeApi { base: job.claude_base.clone(), api_key: job.api_key.clone().unwrap_or_default(), model: model.clone().unwrap_or_else(|| DEFAULT_CLAUDE_MODEL.into()) }),
        OcrEngineConfig::Codex => Box::new(CodexCli::new()),
    };
    execute_with(engine.as_ref(), job.result_id, &job.images, progress)
}

pub fn execute_with(engine: &dyn OcrEngine, result_id: String, images: &[(u64, Vec<u8>)], progress: &dyn Fn(usize, usize)) -> Result<OcrResult> {
    let total = images.len();
    let mut res = OcrResult { result_id, engine: engine.name().to_string(), pages: vec![], failures: vec![] };
    for (i, (pid, jpeg)) in images.iter().enumerate() {
        let (w, h) = image::load_from_memory(jpeg).map(|im| (im.width(), im.height())).unwrap_or((0, 0));
        match engine.recognize(jpeg, w, h) {
            Ok(r) => res.pages.push(OcrPageResult { page_id: *pid, text: r.text, words: r.words }),
            Err(e) => {
                let fatal = matches!(e.code, "OCR_LANG_MISSING" | "OCR_UNAVAILABLE");
                res.failures.push(OcrFailure { page_id: *pid, message: e.message.clone() });
                if fatal && i == 0 {
                    return Err(e);
                }
            }
        }
        progress(i + 1, total);
    }
    Ok(res)
}
