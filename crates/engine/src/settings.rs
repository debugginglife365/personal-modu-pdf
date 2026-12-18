//! 앱 설정(%LOCALAPPDATA%\ModuPDF\settings.json). 문서 내용·서명·API 키는 저장하지 않는다.
use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct OcrSettings {
    pub engine: String,
    pub local_base_url: String,
    pub local_model: String,
    pub claude_model: String,
}
impl Default for OcrSettings {
    fn default() -> Self {
        OcrSettings { engine: "windows".into(), local_base_url: "http://localhost:11434".into(), local_model: String::new(), claude_model: crate::ocr::DEFAULT_CLAUDE_MODEL.into() }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub check_updates_on_start: bool,
    pub theme: String,
    pub view_mode: String,
    pub default_dpi: u32,
    pub ocr: OcrSettings,
    pub recent_files: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { check_updates_on_start: true, theme: "system".into(), view_mode: "continuous".into(), default_dpi: 200, ocr: OcrSettings::default(), recent_files: vec![] }
    }
}

impl Settings {
    pub fn sanitize(mut self) -> Self {
        if !["system", "light", "dark"].contains(&self.theme.as_str()) {
            self.theme = "system".into();
        }
        if !["continuous", "single", "two"].contains(&self.view_mode.as_str()) {
            self.view_mode = "continuous".into();
        }
        self.default_dpi = self.default_dpi.clamp(72, 600);
        if !["windows", "local_http", "claude", "codex"].contains(&self.ocr.engine.as_str()) {
            self.ocr.engine = "windows".into();
        }
        self.recent_files.truncate(10);
        self
    }
}

pub fn default_path() -> Option<PathBuf> {
    crate::vault::default_dir().and_then(|d| d.parent().map(|p| p.join("settings.json")))
}

pub fn load(path: &Path) -> Settings {
    std::fs::read(path).ok().and_then(|b| serde_json::from_slice::<Settings>(&b).ok()).map(|s| s.sanitize()).unwrap_or_default()
}

pub fn save(path: &Path, s: &Settings) -> Result<Settings> {
    let s = s.clone().sanitize();
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = path.with_extension("json-part");
    std::fs::write(&tmp, serde_json::to_vec_pretty(&s).map_err(|e| Error::internal(e.to_string()))?)?;
    std::fs::rename(&tmp, path)?;
    Ok(s)
}
