//! 세션: 열린 파일(source), 작업 문서(doc), 쪽 목록·오버레이·실행 취소.
use crate::error::{Error, Result};
use crate::diag;
use crate::qpdf;
use crate::rt::pdfium;
use crate::types::*;
use pdfium_render::prelude::*;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

pub struct Source {
    pub id: u32,
    pub name: String,
    pub path: Option<PathBuf>,
    pub doc: PdfDocument<'static>,
    pub password: Option<String>,
    /// 기본 쪽(고유 회전 적용) 크기 pt
    pub sizes: Vec<(f32, f32)>,
    pub encrypted: bool,
    /// 열 때 손상 복구를 거쳤는지
    pub repaired: bool,
    /// 손상 복구 중에서도 마지막 단계인 호환 열기(pypdf로 다시 쓰기)를 거쳤는지
    pub via_pypdf: bool,
    pub bytes: std::sync::Arc<Vec<u8>>,
}

#[derive(Clone)]
pub struct StoredImage {
    pub png: std::sync::Arc<Vec<u8>>,
    pub w: u32,
    pub h: u32,
}

pub struct Document {
    pub id: u32,
    pub name: String,
    pub path: Option<PathBuf>,
    pub pages: Vec<Page>,
    pub undo: Vec<Vec<Page>>,
    pub redo: Vec<Vec<Page>>,
    pub rev: u64,
    pub dirty: bool,
    pub encrypted: bool,
    pub candidates: Vec<MaskCandidate>,
}

pub struct Session {
    pub sources: HashMap<u32, Source>,
    pub docs: BTreeMap<u32, Document>,
    pub images: HashMap<u32, StoredImage>,
    next_source: u32,
    next_doc: u32,
    next_image: u32,
    pub(crate) next_id: u64,
    pub thumbs: crate::render::ThumbCache,
    pub ocr_plans: HashMap<String, crate::ocr::StoredPlan>,
    pub ocr_results: HashMap<String, crate::ocr::OcrResult>,
    pub api_key: Option<String>,
    pub claude_base: String,
    /// 마지막 열기가 호환 열기(pypdf)로 이루어졌는지
    pub last_open_pypdf: bool,
    pub last_open_compat: bool,
    /// 복사한 쪽(원본 탭을 닫아도 붙여 넣을 수 있게 source를 붙잡는다)
    pub clip: Option<crate::clip::Clip>,
}

const UNDO_LIMIT: usize = 100;

impl Default for Session {
    fn default() -> Self {
        Self::new()
    }
}

impl Session {
    pub fn new() -> Self {
        Session {
            sources: HashMap::new(),
            docs: BTreeMap::new(),
            images: HashMap::new(),
            next_source: 1,
            next_doc: 1,
            next_image: 1,
            next_id: 1,
            thumbs: crate::render::ThumbCache::new(128 * 1024 * 1024),
            ocr_plans: HashMap::new(),
            ocr_results: HashMap::new(),
            api_key: None,
            claude_base: crate::ocr::CLAUDE_BASE.to_string(),
            last_open_pypdf: false,
            last_open_compat: false,
            clip: None,
        }
    }

    pub fn reserve_ids(&mut self, upto: u64) {
        if upto > self.next_id {
            self.next_id = upto;
        }
    }

    /// 여러 쪽에 오버레이를 한 번에 넣는다(실행 취소 1번)
    pub fn apply_overlay_batch(&mut self, id: u32, batch: Vec<(u64, Vec<Overlay>)>) -> Result<()> {
        self.edit(id, |pages| {
            for (pid, ovs) in batch {
                let p = pages.iter_mut().find(|p| p.id == pid).ok_or_else(|| Error::no_page(pid))?;
                p.overlays.extend(ovs);
            }
            Ok(())
        })
    }

    pub fn new_id(&mut self) -> u64 {
        let v = self.next_id;
        self.next_id += 1;
        v
    }

    // ---------- 열기 ----------

    /// 바이트로 열기. 손상이면 qpdf로 복구해 다시 시도한다. 반환: (source id, 복구 여부)
    pub fn add_source(&mut self, name: &str, path: Option<PathBuf>, bytes: Vec<u8>, password: Option<&str>) -> Result<u32> {
        let pdf = pdfium()?;
        // PDF 머리글이 파일 어디에도 없으면 엔진에 넘기기 전에 알려 준다(문서 보안 암호화 등)
        let probe = diag::probe(&bytes);
        if probe.not_pdf() {
            return Err(diag::not_pdf_error(&probe));
        }
        let mut repaired = false;
        let mut via_pypdf = false;
        let mut data = bytes;
        let mut pw = password.map(|s| s.to_string());
        let loaded = match pdf.load_pdf_from_byte_vec(data.clone(), password) {
            Ok(d) => d,
            Err(e) => {
                let engine_msg = format!("{e:?}");
                let err: Error = e.into();
                match err.code {
                    "PASSWORD_REQUIRED" => {
                        return Err(if password.is_some() {
                            Error::new("PASSWORD_WRONG", "암호가 맞지 않습니다")
                        } else {
                            let mut e = err;
                            if let Some(p) = &path {
                                e.detail = Some(p.display().to_string());
                            }
                            e
                        })
                    }
                    "CORRUPT" | "INTERNAL" | "FILE_NOT_FOUND" => {
                        let mut notes: Vec<String> = vec![format!("PDF 엔진 오류: {engine_msg}")];
                        let mut blocked: Option<Error> = None;
                        let mut result = None;
                        // 1) 외부 프로그램 없이 앞뒤 쓰레기 데이터 제거
                        match diag::cheap_repair(&data) {
                            Some(fixed) => match pdf.load_pdf_from_byte_vec(fixed.clone(), password) {
                                Ok(d) => {
                                    data = fixed;
                                    repaired = true;
                                    result = Some(d);
                                }
                                Err(e2) => notes.push(format!("앞뒤 쓰레기 제거 후에도 실패: {e2:?}")),
                            },
                            None => notes.push("앞뒤 쓰레기 제거: 바꿀 것 없음".into()),
                        }
                        // 2) qpdf로 구조 복구
                        if result.is_none() {
                            if !qpdf::available() {
                                notes.push("복구 도구(qpdf): 설치 폴더에서 찾지 못함".into());
                            } else {
                                let tin = qpdf::TempFile::new("in");
                                let tout = qpdf::TempFile::new("out");
                                match tin.write(&data) {
                                    Err(e) => notes.push(format!("임시 파일을 쓰지 못함: {} {}", e.message, e.detail.unwrap_or_default())),
                                    Ok(()) => match qpdf::repair(tin.path(), tout.path(), password) {
                                        Ok(()) => match tout.read() {
                                            Ok(fixed) => match pdf.load_pdf_from_byte_vec(fixed.clone(), password) {
                                                Ok(d) => {
                                                    data = fixed;
                                                    repaired = true;
                                                    result = Some(d);
                                                }
                                                Err(e2) => notes.push(format!("복구 후에도 PDF 엔진이 열지 못함: {e2:?}")),
                                            },
                                            Err(e) => notes.push(format!("복구 결과를 읽지 못함: {}", e.message)),
                                        },
                                        Err(e) if e.code == "QPDF_BLOCKED" => blocked = Some(e),
                                        Err(e) => notes.push(format!("복구 도구(qpdf) 실패: {} {}", e.message, e.detail.unwrap_or_default())),
                                    },
                                }
                            }
                        }
                        // 3) 호환 열기: pypdf로 읽어 새 PDF로 다시 쓴다(스캐너·복합기 PDF의 파서 호환성 문제 대응)
                        if result.is_none() {
                            if !crate::pyfix::available() {
                                notes.push("호환 열기(pypdf): 설치 폴더에서 찾지 못함".into());
                            } else {
                                match crate::pyfix::rewrite(&data, password) {
                                    // 다시 쓴 파일은 암호가 풀린 상태다
                                    Ok(fixed) => match pdf.load_pdf_from_byte_vec(fixed.clone(), None) {
                                        Ok(d) => {
                                            data = fixed;
                                            repaired = true;
                                            via_pypdf = true;
                                            result = Some(d);
                                        }
                                        Err(e2) => notes.push(format!("호환 열기(pypdf)로 다시 쓴 뒤에도 PDF 엔진이 열지 못함: {e2:?}")),
                                    },
                                    Err(m) => notes.push(format!("호환 열기(pypdf) 실패: {m}")),
                                }
                            }
                        }
                        match result {
                            Some(d) if via_pypdf => {
                                pw = None;
                                d
                            }
                            Some(d) => {
                                pw = password.map(|s| s.to_string());
                                d
                            }
                            None => {
                                notes.push(probe.describe());
                                let detail = notes.join("\n");
                                return Err(match blocked {
                                    Some(b) => Error::new("QPDF_BLOCKED", b.message).with_detail(format!("{detail}\nqpdf 실행 오류: {}", b.detail.unwrap_or_default())),
                                    None => Error::new("CORRUPT", "손상된 PDF라 복구하지 못했습니다").with_detail(detail),
                                });
                            }
                        }
                    }
                    _ => return Err(err),
                }
            }
        };
        let n = loaded.pages().len();
        let mut sizes = Vec::with_capacity(n as usize);
        for i in 0..n {
            let r = loaded.pages().page_size(i)?;
            sizes.push((r.width().value, r.height().value));
        }
        let id = self.next_source;
        self.next_source += 1;
        self.sources.insert(
            id,
            Source { id, name: name.to_string(), path, doc: loaded, encrypted: pw.is_some(), password: pw, sizes, repaired, via_pypdf, bytes: std::sync::Arc::new(data) },
        );
        Ok(id)
    }

    pub(crate) fn make_pages(&mut self, source: u32) -> Vec<Page> {
        let sizes = self.sources[&source].sizes.clone();
        sizes
            .iter()
            .enumerate()
            .map(|(i, (w, h))| Page {
                id: self.new_id(),
                src: PageSrc::Source { source, page: i as u32 },
                rot: 0,
                deleted: false,
                crop: None,
                adjust: None,
                overlays: vec![],
                w_pt: *w,
                h_pt: *h,
                has_mask: false,
                ocr: None,
                has_ocr: false,
            })
            .collect()
    }

    pub fn new_doc_from_source(&mut self, source: u32, name: Option<String>) -> Result<u32> {
        let pages = self.make_pages(source);
        let s = &self.sources[&source];
        let (nm, path, enc) = (name.unwrap_or_else(|| s.name.clone()), s.path.clone(), s.encrypted);
        let id = self.next_doc;
        self.next_doc += 1;
        self.docs.insert(id, Document { id, name: nm, path, pages, undo: vec![], redo: vec![], rev: 1, dirty: false, encrypted: enc, candidates: vec![] });
        Ok(id)
    }

    pub fn open_bytes(&mut self, name: &str, bytes: Vec<u8>, password: Option<&str>) -> Result<DocState> {
        let sid = self.add_source(name, None, bytes, password)?;
        let did = self.new_doc_from_source(sid, None)?;
        self.state(did)
    }

    pub fn open_path(&mut self, path: &Path, password: Option<&str>) -> Result<(DocState, bool)> {
        self.last_open_pypdf = false;
        self.last_open_compat = false;
        let mut bytes = std::fs::read(path).map_err(|e| {
            let code = e.raw_os_error().map(|c| format!("OS 오류 코드 {c}")).unwrap_or_default();
            let mut er: Error = e.into();
            er.detail = Some(format!("{} {code}", path.display()).trim().to_string());
            er
        })?;
        let mut compat_note = None;
        if diag::probe(&bytes).not_pdf() {
            match crate::compat::read_via_python(path) {
                Ok(b) if !diag::probe(&b).not_pdf() => { bytes = b; self.last_open_compat = true; }
                Ok(b) => compat_note = Some(format!("Python 보조 읽기로도 PDF가 아니었습니다: {}", diag::probe(&b).describe())),
                Err(e) => compat_note = Some(format!("Python 보조 읽기를 쓰지 못했습니다: {e}")),
            }
        }
        let name = path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "문서.pdf".into());
        let sid = match self.add_source(&name, Some(path.to_path_buf()), bytes, password) {
            Ok(s) => s,
            Err(mut e) => {
                if let Some(n) = compat_note { e.detail = Some(match e.detail.take() { Some(d) => format!("{d}\n{n}"), None => n }); }
                return Err(e);
            }
        };
        let repaired = self.sources[&sid].repaired;
        self.last_open_pypdf = self.sources[&sid].via_pypdf;
        let did = self.new_doc_from_source(sid, None)?;
        Ok((self.state(did)?, repaired))
    }

    pub fn open_documents(&mut self, paths: &[PathBuf], passwords: &HashMap<String, String>) -> OpenResult {
        let mut r = OpenResult { opened: vec![], failed: vec![], warnings: vec![] };
        for p in paths {
            let pw = passwords.get(&p.display().to_string()).map(|s| s.as_str());
            match self.open_path(p, pw) {
                Ok((st, repaired)) => {
                    // Python 보조 읽기로 연 것은 따로 알리지 않는다(그런 환경에서는 매번 뜬다)
                    if self.last_open_pypdf {
                        r.warnings.push(DocWarning { doc_id: st.id, message: "PDF 엔진이 열지 못해 호환 열기(pypdf)로 다시 써서 열었습니다. 일부 내용이 빠졌을 수 있으니 확인하세요.".into() });
                    } else if repaired {
                        r.warnings.push(DocWarning { doc_id: st.id, message: "손상된 파일이라 복구해서 열었습니다. 일부 내용이 빠졌을 수 있으니 확인하세요.".into() });
                    }
                    r.opened.push(st)
                }
                Err(e) => r.failed.push(FailedOpen { path: p.display().to_string(), code: e.code.to_string(), message: e.message, detail: e.detail }),
            }
        }
        r
    }

    pub fn close_document(&mut self, id: u32) -> Result<()> {
        self.docs.remove(&id).ok_or_else(|| Error::no_doc(id))?;
        self.thumbs.drop_doc(id);
        // 어느 문서도 쓰지 않는 source 정리
        let used: std::collections::HashSet<u32> = self
            .docs
            .values()
            .flat_map(|d| d.pages.iter().chain(d.undo.iter().flatten()).chain(d.redo.iter().flatten()))
            .chain(self.clip.iter().flat_map(|c| c.pages.iter()))
            .filter_map(|p| if let PageSrc::Source { source, .. } = p.src { Some(source) } else { None })
            .collect();
        self.sources.retain(|k, _| used.contains(k));
        Ok(())
    }

    pub fn list_documents(&self) -> Vec<DocSummary> {
        self.docs.values().map(|d| DocSummary { id: d.id, name: d.name.clone(), page_count: d.pages.iter().filter(|p| !p.deleted).count(), dirty: d.dirty, rev: d.rev }).collect()
    }

    pub fn doc(&self, id: u32) -> Result<&Document> {
        self.docs.get(&id).ok_or_else(|| Error::no_doc(id))
    }

    pub fn state(&self, id: u32) -> Result<DocState> {
        let d = self.doc(id)?;
        Ok(DocState {
            id: d.id,
            name: d.name.clone(),
            path: d.path.as_ref().map(|p| p.display().to_string()),
            pages: d.pages.clone(),
            rev: d.rev,
            can_undo: !d.undo.is_empty(),
            can_redo: !d.redo.is_empty(),
            dirty: d.dirty,
            encrypted: d.encrypted,
        })
    }

    /// 열린 원본 파일 경로인지(덮어쓰기 방지)
    pub fn is_open_source_path(&self, p: &Path) -> bool {
        let canon = |x: &Path| x.canonicalize().unwrap_or_else(|_| x.to_path_buf());
        let c = canon(p);
        self.sources.values().filter_map(|s| s.path.as_ref()).any(|sp| canon(sp) == c)
            || self.docs.values().filter_map(|d| d.path.as_ref()).any(|sp| canon(sp) == c)
    }

    // ---------- 편집 공통 ----------

    pub(crate) fn edit<R>(&mut self, id: u32, f: impl FnOnce(&mut Vec<Page>) -> Result<R>) -> Result<R> {
        let d = self.docs.get_mut(&id).ok_or_else(|| Error::no_doc(id))?;
        let snapshot = d.pages.clone();
        let r = f(&mut d.pages)?;
        for p in d.pages.iter_mut() {
            p.has_mask = p.overlays.iter().any(|o| o.is_mask());
            p.has_ocr = p.ocr.is_some();
        }
        d.undo.push(snapshot);
        if d.undo.len() > UNDO_LIMIT {
            d.undo.remove(0);
        }
        d.redo.clear();
        d.rev += 1;
        d.dirty = true;
        self.thumbs.drop_doc(id);
        Ok(r)
    }

    pub fn undo(&mut self, id: u32) -> Result<DocState> {
        let d = self.docs.get_mut(&id).ok_or_else(|| Error::no_doc(id))?;
        if let Some(prev) = d.undo.pop() {
            let cur = std::mem::replace(&mut d.pages, prev);
            d.redo.push(cur);
            d.rev += 1;
            d.dirty = true;
            self.thumbs.drop_doc(id);
        }
        self.state(id)
    }

    pub fn redo(&mut self, id: u32) -> Result<DocState> {
        let d = self.docs.get_mut(&id).ok_or_else(|| Error::no_doc(id))?;
        if let Some(next) = d.redo.pop() {
            let cur = std::mem::replace(&mut d.pages, next);
            d.undo.push(cur);
            d.rev += 1;
            d.dirty = true;
            self.thumbs.drop_doc(id);
        }
        self.state(id)
    }

    pub fn mark_saved(&mut self, id: u32) {
        if let Some(d) = self.docs.get_mut(&id) {
            d.dirty = false;
        }
    }

    pub(crate) fn check_ids(pages: &[Page], ids: &[u64]) -> Result<()> {
        for i in ids {
            if !pages.iter().any(|p| p.id == *i) {
                return Err(Error::no_page(*i));
            }
        }
        Ok(())
    }

    // ---------- 쪽 편집 ----------

    pub fn pages_set_deleted(&mut self, id: u32, ids: &[u64], deleted: bool) -> Result<DocState> {
        self.edit(id, |pages| {
            Self::check_ids(pages, ids)?;
            for p in pages.iter_mut().filter(|p| ids.contains(&p.id)) {
                p.deleted = deleted;
            }
            Ok(())
        })?;
        self.state(id)
    }

    pub fn pages_rotate(&mut self, id: u32, ids: &[u64], delta: i32) -> Result<DocState> {
        if ![90, -90, 180, -180, 270, -270].contains(&delta) {
            return Err(Error::invalid("회전은 90, -90, 180만 가능합니다"));
        }
        self.edit(id, |pages| {
            Self::check_ids(pages, ids)?;
            for p in pages.iter_mut().filter(|p| ids.contains(&p.id)) {
                p.rot = ((p.rot as i32 + delta).rem_euclid(360)) as u16;
            }
            Ok(())
        })?;
        self.state(id)
    }

    pub fn pages_move(&mut self, id: u32, ids: &[u64], before: Option<u64>) -> Result<DocState> {
        self.edit(id, |pages| {
            Self::check_ids(pages, ids)?;
            if let Some(b) = before {
                if !pages.iter().any(|p| p.id == b) {
                    return Err(Error::no_page(b));
                }
                if ids.contains(&b) {
                    return Ok(()); // 자기 자신 앞: 변화 없음
                }
            }
            let mut moving: Vec<Page> = vec![];
            let mut rest: Vec<Page> = vec![];
            for p in pages.drain(..) {
                if ids.contains(&p.id) {
                    moving.push(p)
                } else {
                    rest.push(p)
                }
            }
            let at = before.and_then(|b| rest.iter().position(|p| p.id == b)).unwrap_or(rest.len());
            for (k, p) in moving.into_iter().enumerate() {
                rest.insert(at + k, p);
            }
            *pages = rest;
            Ok(())
        })?;
        self.state(id)
    }

    /// 보이는(삭제 표시가 아닌) 쪽들의 순서를 거꾸로. 삭제 표시된 쪽은 제자리를 지킨다.
    pub fn pages_reverse(&mut self, id: u32) -> Result<DocState> {
        self.edit(id, |pages| {
            let slots: Vec<usize> = pages.iter().enumerate().filter(|(_, p)| !p.deleted).map(|(i, _)| i).collect();
            let mut vis: Vec<Page> = slots.iter().map(|i| pages[*i].clone()).collect();
            vis.reverse();
            for (slot, p) in slots.into_iter().zip(vis) {
                pages[slot] = p;
            }
            Ok(())
        })?;
        self.state(id)
    }

    /// 한 쪽의 오버레이를 한꺼번에 지운다(실행 취소 한 번). `only_masks`면 가림상자만.
    pub fn overlays_clear(&mut self, id: u32, page: u64, only_masks: bool) -> Result<usize> {
        let mut removed = 0;
        self.edit(id, |pages| {
            let p = pages.iter_mut().find(|p| p.id == page).ok_or_else(|| Error::no_page(page))?;
            let n = p.overlays.len();
            p.overlays.retain(|o| only_masks && !o.is_mask());
            removed = n - p.overlays.len();
            if removed == 0 {
                return Err(Error::new("NO_SUCH_OVERLAY", "지울 항목이 없습니다"));
            }
            Ok(())
        })?;
        Ok(removed)
    }

    pub fn pages_duplicate(&mut self, id: u32, ids: &[u64]) -> Result<(DocState, Vec<u64>)> {
        let mut counter = self.next_id;
        let mut new_ids = vec![];
        self.edit(id, |pages| {
            Self::check_ids(pages, ids)?;
            // 선택된 쪽을 문서 순서대로, 연속 묶음마다 묶음 뒤에 복제본을 둔다
            let mut out: Vec<Page> = vec![];
            let mut group: Vec<Page> = vec![];
            let flush = |out: &mut Vec<Page>, group: &mut Vec<Page>, counter: &mut u64, new_ids: &mut Vec<u64>| {
                for p in group.iter() {
                    let mut c = p.clone();
                    c.id = *counter;
                    *counter += 1;
                    for o in c.overlays.iter_mut() {
                        o.set_id(*counter);
                        *counter += 1;
                    }
                    new_ids.push(c.id);
                    out.push(c);
                }
                group.clear();
            };
            for p in pages.drain(..) {
                if ids.contains(&p.id) {
                    group.push(p.clone());
                    out.push(p);
                } else {
                    flush(&mut out, &mut group, &mut counter, &mut new_ids);
                    out.push(p);
                }
            }
            flush(&mut out, &mut group, &mut counter, &mut new_ids);
            *pages = out;
            Ok(())
        })?;
        self.next_id = counter;
        Ok((self.state(id)?, new_ids))
    }

    pub fn pages_insert_blank(&mut self, id: u32, before: Option<u64>, count: usize, size: BlankSize, like: Option<u64>) -> Result<(DocState, Vec<u64>)> {
        if count == 0 || count > 500 {
            return Err(Error::invalid("빈 쪽은 1~500장까지 넣을 수 있습니다"));
        }
        let (w, h) = match size {
            BlankSize::A4 => (595.28, 841.89),
            BlankSize::Letter => (612.0, 792.0),
            BlankSize::Custom { w_pt, h_pt } => (w_pt, h_pt),
            BlankSize::Same => {
                let d = self.doc(id)?;
                let r = like.or(before).and_then(|i| d.pages.iter().find(|p| p.id == i)).or_else(|| d.pages.first());
                match r {
                    Some(p) => {
                        if p.rot % 180 == 90 {
                            (p.h_pt, p.w_pt)
                        } else {
                            (p.w_pt, p.h_pt)
                        }
                    }
                    None => (595.28, 841.89),
                }
            }
        };
        if !(10.0..=14400.0).contains(&w) || !(10.0..=14400.0).contains(&h) {
            return Err(Error::invalid("쪽 크기가 올바르지 않습니다"));
        }
        let ids: Vec<u64> = (0..count).map(|_| self.new_id()).collect();
        let new: Vec<Page> = ids
            .iter()
            .map(|i| Page { id: *i, src: PageSrc::Blank { w_pt: w, h_pt: h }, rot: 0, deleted: false, crop: None, adjust: None, overlays: vec![], w_pt: w, h_pt: h, has_mask: false, ocr: None, has_ocr: false })
            .collect();
        self.insert_pages(id, before, new)?;
        Ok((self.state(id)?, ids))
    }

    pub(crate) fn insert_pages(&mut self, id: u32, before: Option<u64>, new: Vec<Page>) -> Result<()> {
        self.edit(id, |pages| {
            let at = match before {
                Some(b) => pages.iter().position(|p| p.id == b).ok_or_else(|| Error::no_page(b))?,
                None => pages.len(),
            };
            for (k, p) in new.into_iter().enumerate() {
                pages.insert(at + k, p);
            }
            Ok(())
        })
    }

    /// 다른 열린 문서의 쪽을 복제해 넣는다(원본 문서는 그대로).
    pub fn pages_insert_from_doc(&mut self, id: u32, before: Option<u64>, from: u32, ids: Option<&[u64]>) -> Result<(DocState, Vec<u64>)> {
        let src_pages: Vec<Page> = {
            let d = self.doc(from)?;
            match ids {
                Some(list) => {
                    Self::check_ids(&d.pages, list)?;
                    d.pages.iter().filter(|p| list.contains(&p.id)).cloned().collect()
                }
                None => d.pages.clone(),
            }
        };
        self.insert_copies(id, before, src_pages.into_iter().filter(|p| !p.deleted).collect())
    }

    /// 쪽을 새 id로 복제해 넣는다
    pub(crate) fn insert_copies(&mut self, id: u32, before: Option<u64>, mut new: Vec<Page>) -> Result<(DocState, Vec<u64>)> {
        for p in new.iter_mut() {
            p.id = self.new_id();
            for o in p.overlays.iter_mut() {
                let nid = self.new_id();
                o.set_id(nid);
            }
        }
        let ids: Vec<u64> = new.iter().map(|p| p.id).collect();
        self.insert_pages(id, before, new)?;
        Ok((self.state(id)?, ids))
    }

    pub fn pages_insert_files(&mut self, id: u32, before: Option<u64>, paths: &[PathBuf], passwords: &HashMap<String, String>) -> Result<(DocState, Vec<u64>, Vec<FailedOpen>)> {
        self.doc(id)?;
        let mut new = vec![];
        let mut failed = vec![];
        for p in paths {
            let pw = passwords.get(&p.display().to_string()).map(|s| s.as_str());
            let r = (|| -> Result<u32> {
                let bytes = std::fs::read(p)?;
                let name = p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                self.add_source(&name, Some(p.to_path_buf()), bytes, pw)
            })();
            match r {
                Ok(sid) => new.extend(self.make_pages(sid)),
                Err(e) => failed.push(FailedOpen { path: p.display().to_string(), code: e.code.to_string(), message: e.message, detail: e.detail }),
            }
        }
        let ids: Vec<u64> = new.iter().map(|p| p.id).collect();
        if !new.is_empty() {
            self.insert_pages(id, before, new)?;
        }
        Ok((self.state(id)?, ids, failed))
    }

    pub fn documents_merge(&mut self, docs: &[u32], name: &str) -> Result<DocState> {
        self.documents_merge_opts(docs, name, false, false)
    }

    /// `interleave`: 문서 두 개를 앞면·뒷면 번갈아 합친다(양면 스캔). `reverse_second`: 두 번째 문서를 거꾸로 읽는다.
    pub fn documents_merge_opts(&mut self, docs: &[u32], name: &str, interleave: bool, reverse_second: bool) -> Result<DocState> {
        if docs.is_empty() {
            return Err(Error::invalid("합칠 문서를 고르세요"));
        }
        let mut pages = vec![];
        if interleave {
            if docs.len() != 2 {
                return Err(Error::invalid("번갈아 합치기는 문서 2개일 때만 됩니다"));
            }
            let a: Vec<Page> = self.doc(docs[0])?.pages.iter().filter(|p| !p.deleted).cloned().collect();
            let mut b: Vec<Page> = self.doc(docs[1])?.pages.iter().filter(|p| !p.deleted).cloned().collect();
            if reverse_second {
                b.reverse();
            }
            for i in 0..a.len().max(b.len()) {
                if let Some(p) = a.get(i) {
                    pages.push(p.clone());
                }
                if let Some(p) = b.get(i) {
                    pages.push(p.clone());
                }
            }
        } else {
            for d in docs {
                let doc = self.doc(*d)?;
                pages.extend(doc.pages.iter().filter(|p| !p.deleted).cloned());
            }
        }
        for p in pages.iter_mut() {
            p.id = self.new_id();
            for o in p.overlays.iter_mut() {
                let nid = self.new_id();
                o.set_id(nid);
            }
        }
        let id = self.next_doc;
        self.next_doc += 1;
        self.docs.insert(id, Document { id, name: name.to_string(), path: None, pages, undo: vec![], redo: vec![], rev: 1, dirty: true, encrypted: false, candidates: vec![] });
        self.state(id)
    }

    pub fn pages_crop(&mut self, id: u32, ids: &[u64], crop: Option<Margins>) -> Result<DocState> {
        if let Some(c) = &crop {
            if c.l < 0.0 || c.t < 0.0 || c.r < 0.0 || c.b < 0.0 || c.l + c.r >= 0.95 || c.t + c.b >= 0.95 {
                return Err(Error::invalid("자르는 여백이 너무 큽니다"));
            }
        }
        self.edit(id, |pages| {
            Self::check_ids(pages, ids)?;
            for p in pages.iter_mut().filter(|p| ids.contains(&p.id)) {
                p.crop = crop;
            }
            Ok(())
        })?;
        self.state(id)
    }

    pub fn pages_adjust(&mut self, id: u32, ids: &[u64], adjust: Option<Adjust>) -> Result<DocState> {
        self.edit(id, |pages| {
            Self::check_ids(pages, ids)?;
            for p in pages.iter_mut().filter(|p| ids.contains(&p.id)) {
                p.adjust = adjust;
            }
            Ok(())
        })?;
        self.state(id)
    }

    // ---------- 오버레이 ----------

    pub fn overlay_add(&mut self, id: u32, page: u64, mut o: Overlay) -> Result<Overlay> {
        if let Overlay::Image { image_id, .. } = &o {
            if !self.images.contains_key(image_id) {
                return Err(Error::new("NO_SUCH_IMAGE", "등록되지 않은 이미지입니다"));
            }
        }
        let nid = self.new_id();
        o.set_id(nid);
        let ov = o.clone();
        self.edit(id, |pages| {
            let p = pages.iter_mut().find(|p| p.id == page).ok_or_else(|| Error::no_page(page))?;
            p.overlays.push(o);
            Ok(())
        })?;
        Ok(ov)
    }

    pub fn overlay_update(&mut self, id: u32, page: u64, o: Overlay) -> Result<Overlay> {
        let oid = o.id();
        let ov = o.clone();
        self.edit(id, |pages| {
            let p = pages.iter_mut().find(|p| p.id == page).ok_or_else(|| Error::no_page(page))?;
            let slot = p.overlays.iter_mut().find(|x| x.id() == oid).ok_or_else(|| Error::new("NO_SUCH_OVERLAY", "없는 오버레이입니다"))?;
            *slot = o;
            Ok(())
        })?;
        Ok(ov)
    }

    pub fn overlay_remove(&mut self, id: u32, page: u64, oid: u64) -> Result<()> {
        self.edit(id, |pages| {
            let p = pages.iter_mut().find(|p| p.id == page).ok_or_else(|| Error::no_page(page))?;
            let n = p.overlays.len();
            p.overlays.retain(|x| x.id() != oid);
            if p.overlays.len() == n {
                return Err(Error::new("NO_SUCH_OVERLAY", "없는 오버레이입니다"));
            }
            Ok(())
        })
    }

    pub fn overlay_repeat(&mut self, id: u32, page: u64, oid: u64, target: RepeatTarget) -> Result<Vec<u64>> {
        let (proto, ids_all): (Overlay, Vec<(u64, usize)>) = {
            let d = self.doc(id)?;
            let p = d.pages.iter().find(|p| p.id == page).ok_or_else(|| Error::no_page(page))?;
            let o = p.overlays.iter().find(|x| x.id() == oid).ok_or_else(|| Error::new("NO_SUCH_OVERLAY", "없는 오버레이입니다"))?.clone();
            (o, d.pages.iter().filter(|p| !p.deleted).enumerate().map(|(i, p)| (p.id, i + 1)).collect())
        };
        let targets: Vec<u64> = ids_all
            .iter()
            .filter(|(pid, n)| {
                *pid != page
                    && match &target {
                        RepeatTarget::All => true,
                        RepeatTarget::Odd => n % 2 == 1,
                        RepeatTarget::Even => n % 2 == 0,
                        RepeatTarget::Pages(v) => v.contains(pid),
                    }
            })
            .map(|(p, _)| *p)
            .collect();
        let mut counter = self.next_id;
        let done = targets.clone();
        self.edit(id, |pages| {
            for p in pages.iter_mut().filter(|p| targets.contains(&p.id)) {
                let mut c = proto.clone();
                c.set_id(counter);
                counter += 1;
                p.overlays.push(c);
            }
            Ok(())
        })?;
        self.next_id = counter;
        Ok(done)
    }

    // ---------- 이미지 저장소(메모리 전용) ----------

    pub fn image_register(&mut self, bytes: &[u8]) -> Result<ImageInfo> {
        let img = image::load_from_memory(bytes)?;
        let rgba = img.to_rgba8();
        self.image_store(rgba)
    }

    pub fn image_store(&mut self, rgba: image::RgbaImage) -> Result<ImageInfo> {
        let (w, h) = rgba.dimensions();
        if w == 0 || h == 0 || w * h > 40_000_000 {
            return Err(Error::invalid("이미지 크기가 올바르지 않습니다"));
        }
        let mut png = Vec::new();
        image::DynamicImage::ImageRgba8(rgba).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)?;
        let id = self.next_image;
        self.next_image += 1;
        self.images.insert(id, StoredImage { png: std::sync::Arc::new(png), w, h });
        Ok(ImageInfo { image_id: id, w_px: w, h_px: h })
    }

    pub fn image_rgba(&self, id: u32) -> Result<image::RgbaImage> {
        let s = self.images.get(&id).ok_or_else(|| Error::new("NO_SUCH_IMAGE", "등록되지 않은 이미지입니다"))?;
        Ok(image::load_from_memory(&s.png)?.to_rgba8())
    }

    /// 서명 스캔용: 흰 배경 투명화·여백 자르기
    pub fn image_prepare(&mut self, id: u32, remove_white: bool, threshold: u8, trim: bool) -> Result<ImageInfo> {
        let mut rgba = self.image_rgba(id)?;
        if remove_white {
            for p in rgba.pixels_mut() {
                let lum = (p[0] as u32 * 299 + p[1] as u32 * 587 + p[2] as u32 * 114) / 1000;
                if lum as u8 >= threshold {
                    p[3] = 0;
                } else if lum as u8 > threshold.saturating_sub(40) {
                    // 가장자리 부드럽게
                    let t = (threshold as u32 - lum) as f32 / 40.0;
                    p[3] = (p[3] as f32 * t.clamp(0.0, 1.0)) as u8;
                }
            }
        }
        if trim {
            let (w, h) = rgba.dimensions();
            let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0u32, 0u32);
            for (x, y, p) in rgba.enumerate_pixels() {
                if p[3] > 8 {
                    x0 = x0.min(x);
                    y0 = y0.min(y);
                    x1 = x1.max(x);
                    y1 = y1.max(y);
                }
            }
            if x1 >= x0 && y1 >= y0 {
                rgba = image::imageops::crop_imm(&rgba, x0, y0, x1 - x0 + 1, y1 - y0 + 1).to_image();
            }
        }
        self.image_store(rgba)
    }
}

#[derive(Debug, Clone, Copy)]
pub enum BlankSize {
    A4,
    Letter,
    Same,
    Custom { w_pt: f32, h_pt: f32 },
}

#[derive(serde::Deserialize)]
#[serde(untagged)]
enum BlankRaw {
    Name(String),
    Custom {
        #[serde(rename = "wPt")]
        w_pt: f32,
        #[serde(rename = "hPt")]
        h_pt: f32,
    },
}

impl<'de> serde::Deserialize<'de> for BlankSize {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        use serde::de::Error as _;
        match BlankRaw::deserialize(d)? {
            BlankRaw::Name(s) => match s.as_str() {
                "a4" => Ok(BlankSize::A4),
                "letter" => Ok(BlankSize::Letter),
                "same" => Ok(BlankSize::Same),
                o => Err(D::Error::custom(format!("알 수 없는 쪽 크기: {o}"))),
            },
            BlankRaw::Custom { w_pt, h_pt } => Ok(BlankSize::Custom { w_pt, h_pt }),
        }
    }
}

#[derive(Debug, Clone)]
pub enum RepeatTarget {
    All,
    Odd,
    Even,
    Pages(Vec<u64>),
}

#[derive(serde::Deserialize)]
#[serde(untagged)]
enum RepeatRaw {
    Name(String),
    Pages(Vec<u64>),
}

impl<'de> serde::Deserialize<'de> for RepeatTarget {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        use serde::de::Error as _;
        match RepeatRaw::deserialize(d)? {
            RepeatRaw::Name(s) => match s.as_str() {
                "all" => Ok(RepeatTarget::All),
                "odd" => Ok(RepeatTarget::Odd),
                "even" => Ok(RepeatTarget::Even),
                o => Err(D::Error::custom(format!("알 수 없는 대상: {o}"))),
            },
            RepeatRaw::Pages(v) => Ok(RepeatTarget::Pages(v)),
        }
    }
}
