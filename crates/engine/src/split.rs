//! 나누기: 선택 추출·범위·N쪽마다·낱장·파일 크기.
use crate::error::{Error, Result};
use crate::session::Session;
use crate::types::*;
use std::path::{Path, PathBuf};

pub fn sanitize_name(s: &str) -> String {
    let t: String = s.chars().map(|c| if r#"\/:*?"<>|"#.contains(c) || c.is_control() { '_' } else { c }).collect();
    let t = t.trim().trim_matches('.').to_string();
    if t.is_empty() {
        "문서".into()
    } else {
        t
    }
}

fn base_name(doc_name: &str) -> String {
    let stem = Path::new(doc_name).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| doc_name.to_string());
    sanitize_name(&stem)
}

/// "1-3,5,7-" 형식. 쪽 번호는 1부터. 반환: 범위(시작,끝) 목록(1부터, 포함)
pub fn parse_ranges(s: &str, max: usize) -> Result<Vec<(usize, usize)>> {
    let mut out = vec![];
    for part in s.split([',', ';']).map(|p| p.trim()).filter(|p| !p.is_empty()) {
        let (a, b) = match part.split_once('-') {
            Some((a, b)) => (a.trim(), b.trim()),
            None => (part, part),
        };
        let parse = |t: &str| t.parse::<usize>().map_err(|_| Error::invalid(format!("쪽 범위를 알 수 없습니다: {part}")));
        let from = if a.is_empty() { 1 } else { parse(a)? };
        let to = if b.is_empty() { max } else { parse(b)? };
        if from == 0 || to == 0 || from > to || to > max {
            return Err(Error::invalid(format!("쪽 범위가 맞지 않습니다: {part} (전체 {max}쪽)")));
        }
        out.push((from, to));
    }
    if out.is_empty() {
        return Err(Error::invalid("쪽 범위를 입력하세요"));
    }
    Ok(out)
}

pub fn unique_path(dir: &Path, name: &str) -> PathBuf {
    let mut p = dir.join(name);
    let mut n = 2;
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) => (s.to_string(), format!(".{e}")),
        None => (name.to_string(), String::new()),
    };
    while p.exists() {
        p = dir.join(format!("{stem} ({n}){ext}"));
        n += 1;
    }
    p
}

impl Session {
    pub fn split_plan(&self, doc: u32, spec: &SplitSpec, opts: &SaveOptions) -> Result<Vec<SplitPart>> {
        let d = self.doc(doc)?;
        let ids: Vec<u64> = d.pages.iter().filter(|p| !p.deleted).map(|p| p.id).collect();
        if ids.is_empty() {
            return Err(Error::invalid("나눌 쪽이 없습니다"));
        }
        let base = base_name(&d.name);
        let n = ids.len();
        let width = n.to_string().len().max(2);
        let mut parts = vec![];
        match spec {
            SplitSpec::Selection { page_ids } => {
                let sel: Vec<u64> = ids.iter().copied().filter(|i| page_ids.contains(i)).collect();
                if sel.is_empty() {
                    return Err(Error::invalid("추출할 쪽을 선택하세요"));
                }
                parts.push(SplitPart { name: format!("{base}_선택{}쪽.pdf", sel.len()), page_ids: sel });
            }
            SplitSpec::Ranges { ranges } => {
                for (a, b) in parse_ranges(ranges, n)? {
                    let label = if a == b { format!("{a:0width$}") } else { format!("{a:0width$}-{b:0width$}") };
                    parts.push(SplitPart { name: format!("{base}_{label}.pdf"), page_ids: ids[a - 1..b].to_vec() });
                }
            }
            SplitSpec::EveryN { n: k } => {
                if *k == 0 {
                    return Err(Error::invalid("N은 1 이상이어야 합니다"));
                }
                for (i, ch) in ids.chunks(*k).enumerate() {
                    let a = i * k + 1;
                    let b = a + ch.len() - 1;
                    let label = if a == b { format!("{a:0width$}") } else { format!("{a:0width$}-{b:0width$}") };
                    parts.push(SplitPart { name: format!("{base}_{label}.pdf"), page_ids: ch.to_vec() });
                }
            }
            SplitSpec::Chapters { level } => {
                let ch = self.chapters(doc, (*level).clamp(1, 6))?;
                if ch.is_empty() {
                    return Err(Error::invalid("이 문서에는 나눌 수 있는 목차(북마크)가 없습니다"));
                }
                let mut starts: Vec<(usize, String)> = ch.iter().map(|c| (c.start, c.title.clone())).collect();
                if starts[0].0 > 1 {
                    starts.insert(0, (1, "앞부분".to_string()));
                }
                let w = starts.len().to_string().len().max(2);
                for (i, (a, title)) in starts.iter().enumerate() {
                    let b = starts.get(i + 1).map(|x| x.0 - 1).unwrap_or(n);
                    let t: String = sanitize_name(title).chars().take(40).collect();
                    parts.push(SplitPart { name: format!("{base}_{:0w$}_{t}.pdf", i + 1), page_ids: ids[a - 1..b].to_vec() });
                }
            }
            SplitSpec::Single => {
                for (i, id) in ids.iter().enumerate() {
                    parts.push(SplitPart { name: format!("{base}_{:0width$}.pdf", i + 1), page_ids: vec![*id] });
                }
            }
            SplitSpec::MaxSize { max_bytes } => {
                if *max_bytes < 1024 {
                    return Err(Error::invalid("최대 크기는 1KB 이상이어야 합니다"));
                }
                let noprog = |_: usize, _: usize| {};
                let size_of = |slice: &[u64]| -> Result<u64> { Ok(self.build_pdf(doc, opts, Some(slice), &noprog)?.bytes.len() as u64) };
                let mut start = 0;
                while start < n {
                    // 지수로 늘려 한도를 넘는 지점을 찾고 이분 탐색
                    let mut lo = 1; // 한 쪽은 무조건 포함
                    let mut hi = 1;
                    while start + hi < n && size_of(&ids[start..start + (hi * 2).min(n - start)])? <= *max_bytes {
                        hi *= 2;
                        lo = hi.min(n - start); // 남은 쪽수를 넘지 않게
                    }
                    let upper = (hi * 2).min(n - start);
                    let (mut l, mut h) = (lo, upper);
                    while l < h {
                        let m = (l + h + 1) / 2;
                        if size_of(&ids[start..start + m])? <= *max_bytes {
                            l = m;
                        } else {
                            h = m - 1;
                        }
                    }
                    let k = l.max(1);
                    let (a, b) = (start + 1, start + k);
                    let label = if a == b { format!("{a:0width$}") } else { format!("{a:0width$}-{b:0width$}") };
                    parts.push(SplitPart { name: format!("{base}_{label}.pdf"), page_ids: ids[start..start + k].to_vec() });
                    start += k;
                }
            }
        }
        Ok(parts)
    }

    pub fn split_save(&self, doc: u32, spec: &SplitSpec, dir: &Path, opts: &SaveOptions, progress: &dyn Fn(usize, usize, &str)) -> Result<Vec<SaveResult>> {
        let parts = self.split_plan(doc, spec, opts)?;
        let total = parts.len();
        let mut out = vec![];
        for (i, p) in parts.iter().enumerate() {
            let path = unique_path(dir, &p.name);
            progress(i, total, &p.name);
            out.push(self.save_document(doc, &path, opts, Some(&p.page_ids), &|_, _| {})?);
        }
        progress(total, total, "");
        Ok(out)
    }
}
