//! 여러 파일 일괄 처리: 같은 저장 옵션(워터마크·압축·숨은 요소 제거 등)을 파일마다 적용해 폴더에 새 파일로 저장한다. 원본은 건드리지 않는다.
use crate::session::Session;
use crate::split::{sanitize_name, unique_path};
use crate::types::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchSpec {
    #[serde(default)]
    pub options: SaveOptions,
    /// 파일 이름 뒤에 붙일 말(예: "_압축")
    #[serde(default)]
    pub suffix: String,
    /// 모든 쪽을 시계 방향으로 돌릴 각도(90 180 270)
    #[serde(default)]
    pub rotate: Option<i32>,
    /// 문서 제목이 있으면 그 제목을 파일 이름으로
    #[serde(default)]
    pub name_from_title: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchItem {
    pub path: String,
    pub output: Option<String>,
    pub ok: bool,
    pub error: Option<String>,
    pub bytes_in: u64,
    pub bytes_out: u64,
    pub pages: usize,
    pub warnings: Vec<String>,
}

impl Session {
    pub fn batch_run(&mut self, paths: &[PathBuf], spec: &BatchSpec, out_dir: &Path, passwords: &HashMap<String, String>, progress: &dyn Fn(usize, usize, &str)) -> Vec<BatchItem> {
        let total = paths.len();
        let mut items = vec![];
        for (i, p) in paths.iter().enumerate() {
            let label = p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            progress(i, total, &label);
            let mut item = BatchItem { path: p.display().to_string(), output: None, ok: false, error: None, bytes_in: std::fs::metadata(p).map(|m| m.len()).unwrap_or(0), bytes_out: 0, pages: 0, warnings: vec![] };
            match self.batch_one(p, spec, out_dir, passwords.get(&p.display().to_string()).map(|s| s.as_str())) {
                Ok((out, bytes, pages, warnings)) => {
                    item.ok = true;
                    item.output = Some(out);
                    item.bytes_out = bytes;
                    item.pages = pages;
                    item.warnings = warnings;
                }
                Err(e) => item.error = Some(match e.detail {
                    Some(d) if !d.is_empty() => format!("{} ({d})", e.message),
                    _ => e.message,
                }),
            }
            items.push(item);
        }
        progress(total, total, "");
        items
    }

    fn batch_one(&mut self, path: &Path, spec: &BatchSpec, out_dir: &Path, password: Option<&str>) -> crate::Result<(String, u64, usize, Vec<String>)> {
        let (st, _repaired) = self.open_path(path, password)?;
        let id = st.id;
        let r = (|| {
            if let Some(deg) = spec.rotate {
                let ids: Vec<u64> = st.pages.iter().filter(|p| !p.deleted).map(|p| p.id).collect();
                self.pages_rotate(id, &ids, deg)?;
            }
            let stem = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "문서".into());
            let base = if spec.name_from_title {
                self.title_file_name(id)?.map(|n| n.trim_end_matches(".pdf").to_string()).unwrap_or(stem)
            } else {
                sanitize_name(&stem)
            };
            let out = unique_path(out_dir, &format!("{base}{}.pdf", spec.suffix));
            let res = self.save_document(id, &out, &spec.options, None, &|_, _| {})?;
            Ok((res.path, res.bytes, res.pages, res.warnings))
        })();
        let _ = self.close_document(id);
        r
    }
}
