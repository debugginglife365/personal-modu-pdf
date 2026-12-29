//! PC판에 있는 나머지 기능의 연결부. 문서를 바꾸는 함수는 새 파일로 저장하고 원본 파일은 건드리지 않는다.
use super::doc::{keep_password, session, PdfPageInfo};
use modupdf_engine::{
    batch::BatchSpec,
    render::{self, Fmt},
    table,
    tools::PaperSize,
    types::{Adjust, Margins, Rect, SaveOptions},
    Session,
};
use std::path::{Path, PathBuf};

fn err(e: modupdf_engine::Error) -> String {
    e.message
}

fn parse<T: serde::de::DeserializeOwned>(json: &str) -> Result<T, String> {
    serde_json::from_str(json).map_err(|e| e.to_string())
}

fn pages(s: &Session, doc: u32) -> Result<Vec<PdfPageInfo>, String> {
    Ok(s.doc(doc).map_err(err)?.pages.iter().filter(|p| !p.deleted).map(|p| {
        let (width, height) = render::display_size(p);
        PdfPageInfo { id: p.id, width, height }
    }).collect())
}

/// [source] 문서의 열기 암호를 유지해 저장한다
fn save_as(s: &Session, doc: u32, source: u32, path: &str, mut opts: SaveOptions) -> Result<(), String> {
    keep_password(source, &mut opts);
    s.save_document(doc, Path::new(path), &opts, None, &|_, _| {}).map(|_| ()).map_err(err)
}

/// 새로 만든 문서를 저장하고 닫는다
fn save_new(s: &mut Session, doc: u32, source: u32, path: &str) -> Result<(), String> {
    let result = parse::<SaveOptions>("{}").and_then(|o| save_as(s, doc, source, path, o));
    let _ = s.close_document(doc);
    result
}

/// 저장 설정(JSON)으로 새 파일: 워터마크, 쪽 번호, 인쇄·복사 제한, 문서 정보, 다른 PDF 겹치기
pub fn save_with(doc: u32, path: String, options_json: String) -> Result<(), String> {
    save_as(&session(), doc, doc, &path, parse(&options_json)?)
}

pub fn document_info(doc: u32) -> Result<Vec<String>, String> {
    let i = session().doc_info(doc).map_err(err)?;
    Ok(vec![i.title, i.author, i.subject, i.keywords])
}

pub fn resize_pages(doc: u32, path: String, paper: String, scale_pct: f32) -> Result<(), String> {
    let mut s = session();
    let spec = parse(&serde_json::json!({"paper": paper, "scalePct": scale_pct}).to_string())?;
    let new = s.resize_document(doc, None, &spec, "resized").map_err(err)?.id;
    save_new(&mut s, new, doc, &path)
}

pub fn split_regions(doc: u32, path: String, cols: u8, rows: u8) -> Result<(), String> {
    let mut s = session();
    let ids: Vec<u64> = pages(&s, doc)?.iter().map(|p| p.id).collect();
    s.pages_split_regions(doc, &ids, cols, rows, false).map_err(err)?;
    save_as(&s, doc, doc, &path, parse("{}")?)
}

pub fn nup(doc: u32, path: String, cols: u8, rows: u8, landscape: bool) -> Result<(), String> {
    let mut s = session();
    let new = s.nup_document(doc, None, cols, rows, PaperSize::A4, landscape, "nup").map_err(err)?.id;
    save_new(&mut s, new, doc, &path)
}

/// 네 변을 [0, 0.45] 비율만큼 잘라낸다
pub fn crop_pages(doc: u32, ids: Vec<u64>, left: f32, top: f32, right: f32, bottom: f32) -> Result<(), String> {
    session().pages_crop(doc, &ids, Some(Margins { l: left, t: top, r: right, b: bottom })).map(|_| ()).map_err(err)
}

pub fn adjust_pages(doc: u32, ids: Vec<u64>, brightness: f32, contrast: f32, grayscale: bool, threshold: bool) -> Result<(), String> {
    let a = Adjust { brightness, contrast, grayscale, threshold };
    session().pages_adjust(doc, &ids, Some(a)).map(|_| ()).map_err(err)
}

/// 기울어진 스캔을 바로잡고 고친 쪽 수를 돌려준다
pub fn deskew_pages(doc: u32, ids: Vec<u64>) -> Result<u32, String> {
    session().pages_deskew(doc, &ids, None).map(|r| r.fixed as u32).map_err(err)
}

pub fn blank_pages(doc: u32) -> Result<Vec<u64>, String> {
    session().blank_detect(doc, 0.0004).map_err(err)
}

pub fn duplicate_pages(doc: u32, ids: Vec<u64>) -> Result<Vec<PdfPageInfo>, String> {
    let mut s = session();
    s.pages_duplicate(doc, &ids).map_err(err)?;
    pages(&s, doc)
}

/// [before] 앞(없으면 맨 뒤)에 [like] 와 같은 크기의 빈 쪽
pub fn insert_blank(doc: u32, before: Option<u64>, like: Option<u64>) -> Result<Vec<PdfPageInfo>, String> {
    let mut s = session();
    s.pages_insert_blank(doc, before, 1, parse("\"same\"")?, like).map_err(err)?;
    pages(&s, doc)
}

pub fn reverse_pages(doc: u32) -> Result<Vec<PdfPageInfo>, String> {
    let mut s = session();
    s.pages_reverse(doc).map_err(err)?;
    pages(&s, doc)
}

pub fn undo_change(doc: u32) -> Result<Vec<PdfPageInfo>, String> {
    let mut s = session();
    s.undo(doc).map_err(err)?;
    pages(&s, doc)
}

fn files_in(dir: &str) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = std::fs::read_dir(dir).map_err(|e| e.to_string())?
        .filter_map(|e| e.ok()).filter(|e| e.path().is_file()).map(|e| e.path().display().to_string()).collect();
    out.sort();
    Ok(out)
}

/// 나누기. [spec_json] 은 {"kind":"ranges","ranges":"1-3,4"} / every_n / single / max_size / chapters
pub fn split_document(doc: u32, spec_json: String, dir: String) -> Result<Vec<String>, String> {
    let s = session();
    let mut opts = parse::<SaveOptions>("{}")?;
    keep_password(doc, &mut opts);
    s.split_save(doc, &parse(&spec_json)?, Path::new(&dir), &opts, &|_, _, _| {}).map_err(err)?;
    files_in(&dir)
}

pub fn export_page_images(doc: u32, dir: String, dpi: u32) -> Result<Vec<String>, String> {
    session().doc_to_images(doc, None, Path::new(&dir), Fmt::Jpg, dpi).map_err(err)
}

pub fn extract_embedded_images(doc: u32, dir: String) -> Result<Vec<String>, String> {
    let out = session().extract_images(doc, None, Path::new(&dir), 32, Fmt::Png).map_err(err)?;
    Ok(out.files.iter().map(|f| if f.starts_with('/') { f.clone() } else { format!("{dir}/{f}") }).collect())
}

pub fn export_text(doc: u32, path: String) -> Result<(), String> {
    let (text, _) = session().doc_to_text(doc, None).map_err(err)?;
    if text.trim().is_empty() {
        return Err("글자가 없습니다. 먼저 글자 인식을 해 주세요".into());
    }
    std::fs::write(path, text).map_err(|e| e.to_string())
}

/// 모든 쪽의 표를 찾아 xlsx 로. 표 개수를 돌려준다
pub fn tables_to_excel(doc: u32, path: String) -> Result<u32, String> {
    let s = session();
    let ids: Vec<u64> = pages(&s, doc)?.iter().map(|p| p.id).collect();
    let tables = s.extract_tables(doc, &ids, Rect::new(0.0, 0.0, 1.0, 1.0), None).map_err(err)?;
    if tables.is_empty() {
        return Err("표를 찾지 못했습니다".into());
    }
    table::write_xlsx(&tables, Path::new(&path)).map_err(err)?;
    Ok(tables.len() as u32)
}

/// 두 파일 비교. 첫 줄은 요약, 이어서 다른 쪽
pub fn compare_files(a: u32, other_path: String) -> Result<Vec<String>, String> {
    let mut s = session();
    let b = s.open_path(Path::new(&other_path), None).map_err(err)?.0.id;
    let report = s.compare_documents(a, b);
    let _ = s.close_document(b);
    let report = report.map_err(err)?;
    let value = serde_json::to_value(&report).map_err(|e| e.to_string())?;
    let mut out = vec![format!(
        "같은 쪽 {}, 바뀐 쪽 {}, 늘어난 쪽 {}, 빠진 쪽 {}",
        report.same, report.changed, report.added_pages, report.removed_pages
    )];
    out.extend(value["rows"].as_array().into_iter().flatten().map(|r| r.to_string()));
    Ok(out)
}

/// 여러 파일에 같은 저장 설정을 적용해 [dir] 에 새 파일로
pub fn batch_files(paths: Vec<String>, options_json: String, suffix: String, dir: String) -> Result<Vec<String>, String> {
    let spec: BatchSpec = parse(&serde_json::json!({
        "options": serde_json::from_str::<serde_json::Value>(&options_json).map_err(|e| e.to_string())?,
        "suffix": suffix,
    }).to_string())?;
    let paths: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
    let items = session().batch_run(&paths, &spec, Path::new(&dir), &Default::default(), &|_, _, _| {});
    if let Some(failed) = items.iter().find(|i| !i.ok) {
        let name = failed.path.rsplit('/').next().unwrap_or("");
        return Err(format!("{name}: {}", failed.error.clone().unwrap_or_default()));
    }
    files_in(&dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::{doc, edit, save};

    #[test]
    fn every_bridge_function_runs() {
        std::env::set_var("MODUPDF_QPDF", "/usr/bin/qpdf");
        let sample = concat!(env!("CARGO_MANIFEST_DIR"), "/tests-data/sample.pdf");
        let tmp = std::env::temp_dir().join(format!("modupdf-bridge-{}", std::process::id()));
        std::fs::create_dir_all(&tmp).unwrap();
        let out = |n: &str| tmp.join(n).display().to_string();
        let dir = |n: &str| {
            let d = tmp.join(n);
            std::fs::create_dir_all(&d).unwrap();
            d.display().to_string()
        };
        let open = |p: &str| doc::open_pdf(p.to_string(), None).doc.expect("open");
        let mut failed: Vec<String> = vec![];
        let mut check = |name: &str, r: Result<String, String>| match r {
            Ok(v) => println!("ok   {name} {v}"),
            Err(e) => failed.push(format!("{name}: {e}")),
        };
        let size = |p: &str| std::fs::metadata(p).map(|m| m.len().to_string()).map_err(|e| e.to_string());

        for (name, json) in [
            ("watermark", r##"{"watermark":{"text":"사본","fontSizePt":60,"color":"#888888","opacity":0.25,"angleDeg":45}}"##),
            ("numbers", r#"{"pageNumbers":{"position":"bottom_center","format":"{n} / {total}","startAt":1}}"#),
            ("permissions", r#"{"permissions":{"allowPrint":false,"allowCopy":false,"allowEdit":false},"password":{"user":"","owner":"pw"}}"#),
            ("info", r#"{"info":{"title":"제목","author":"나","subject":"","keywords":""}}"#),
        ] {
            let d = open(sample);
            let p = out(&format!("{name}.pdf"));
            check(name, save_with(d.id, p.clone(), json.into()).and_then(|_| size(&p)));
        }
        let stamp = format!(r#"{{"stamp":{{"path":"{sample}","page":1,"under":false,"firstOnly":false}}}}"#);
        let d = open(sample);
        check("stamp", save_with(d.id, out("stamp.pdf"), stamp).and_then(|_| size(&out("stamp.pdf"))));
        check("info read", document_info(open(&out("info.pdf")).id).map(|v| v.join("|")));

        let d = open(sample);
        let first = d.pages[0].id;
        check("resize", resize_pages(d.id, out("resize.pdf"), "a5".into(), 100.0).and_then(|_| size(&out("resize.pdf"))));
        check("regions", split_regions(open(sample).id, out("regions.pdf"), 2, 1).map(|_| open(&out("regions.pdf")).pages.len().to_string()));
        check("nup", nup(open(sample).id, out("nup.pdf"), 2, 1, true).map(|_| open(&out("nup.pdf")).pages.len().to_string()));
        check("crop", crop_pages(d.id, vec![first], 0.1, 0.1, 0.1, 0.1).and_then(|_| save::save_pdf(d.id, out("crop.pdf"))).and_then(|_| size(&out("crop.pdf"))));
        check("adjust", adjust_pages(d.id, vec![first], 0.1, 0.2, true, false).and_then(|_| save::save_pdf(d.id, out("adjust.pdf"))).and_then(|_| size(&out("adjust.pdf"))));
        check("deskew", deskew_pages(d.id, vec![first]).map(|n| n.to_string()));
        let d = open(sample);
        let first = d.pages[0].id;
        check("blank", blank_pages(d.id).map(|v| v.len().to_string()));
        check("duplicate", duplicate_pages(d.id, vec![first]).map(|p| p.len().to_string()));
        check("insert", insert_blank(d.id, Some(first), Some(first)).map(|p| p.len().to_string()));
        check("reverse", reverse_pages(d.id).map(|p| p.len().to_string()));
        check("undo", undo_change(d.id).map(|p| p.len().to_string()));
        for (name, spec) in [("split ranges", r#"{"kind":"ranges","ranges":"1,2-3"}"#), ("split every", r#"{"kind":"every_n","n":2}"#), ("split single", r#"{"kind":"single"}"#), ("split size", r#"{"kind":"max_size","maxBytes":30000}"#)] {
            check(name, split_document(open(sample).id, spec.into(), dir(name)).map(|v| v.len().to_string()));
        }
        check("to images", export_page_images(open(sample).id, dir("img"), 100).map(|v| v.len().to_string()));
        check("embedded", extract_embedded_images(open(sample).id, dir("emb")).map(|v| v.len().to_string()));
        check("text", export_text(open(sample).id, out("t.txt")).and_then(|_| size(&out("t.txt"))));
        check("excel", tables_to_excel(open(sample).id, out("t.xlsx")).map(|n| n.to_string()));
        check("compare", compare_files(open(sample).id, out("watermark.pdf")).map(|v| v[0].clone()));
        check("batch", batch_files(vec![sample.into(), out("info.pdf")], r#"{"stripHidden":true}"#.into(), "_정리".into(), dir("batch")).map(|v| v.len().to_string()));
        let d = open(sample);
        let rect = edit::EditRect { x: 0.1, y: 0.1, w: 0.3, h: 0.05 };
        check("highlight", edit::add_highlight(d.id, d.pages[0].id, rect.clone()).map(|i| i.to_string()));
        check("text overlay", edit::add_text(d.id, d.pages[0].id, rect, "가나다".into(), 16.0, false).and_then(|i| edit::set_text(d.id, d.pages[0].id, i, "고친 글자".into())).and_then(|_| save::save_pdf(d.id, out("ov.pdf"))).and_then(|_| size(&out("ov.pdf"))));
        let d = open(sample);
        check("words", doc::page_words(d.id, d.pages[0].id).map(|w| w.len().to_string()));
        std::fs::remove_dir_all(&tmp).ok();
        assert!(failed.is_empty(), "{failed:#?}");
    }
}

#[cfg(test)]
mod password_tests {
    use super::*;
    use crate::api::{doc, edit, ocr, save, tools};

    /// 암호 문서를 어떤 방법으로 저장해도 암호 없이는 열리지 않아야 한다(해제만 예외)
    #[test]
    fn saved_files_stay_locked() {
        std::env::set_var("MODUPDF_QPDF", "/usr/bin/qpdf");
        let sample = concat!(env!("CARGO_MANIFEST_DIR"), "/tests-data/sample.pdf");
        let tmp = std::env::temp_dir().join(format!("modupdf-lock-{}", std::process::id()));
        std::fs::create_dir_all(&tmp).unwrap();
        let out = |n: &str| tmp.join(n).display().to_string();
        let locked = out("locked.pdf");
        modupdf_engine::qpdf::encrypt(Path::new(sample), Path::new(&locked), "1234", "1234").unwrap();
        let open = || doc::open_pdf(locked.clone(), Some("1234".into())).doc.expect("open");
        let still_locked = |p: &str| {
            let plain = doc::open_pdf(p.to_string(), None);
            assert!(plain.locked && plain.doc.is_none(), "암호가 풀림: {p}");
            assert!(doc::open_pdf(p.to_string(), Some("1234".into())).doc.is_some(), "암호로 안 열림: {p}");
        };

        save::save_pdf(open().id, out("a.pdf")).unwrap();
        save_with(open().id, out("b.pdf"), r##"{"watermark":{"text":"사본","fontSizePt":60,"color":"#888888","opacity":0.25,"angleDeg":45}}"##.into()).unwrap();
        save_with(open().id, out("c.pdf"), r#"{"permissions":{"allowPrint":false,"allowCopy":false,"allowEdit":false},"password":{"user":"","owner":"pw"}}"#.into()).unwrap();
        resize_pages(open().id, out("d.pdf"), "a5".into(), 100.0).unwrap();
        nup(open().id, out("e.pdf"), 2, 1, true).unwrap();
        split_regions(open().id, out("f.pdf"), 2, 1).unwrap();
        tools::compress_pdf(open().id, out("g.pdf"), 100, 60).unwrap();
        let d = open();
        tools::save_selected(d.id, vec![d.pages[0].id], out("h.pdf")).unwrap();
        for name in ["a", "b", "c", "d", "e", "f", "g", "h"] {
            still_locked(&out(&format!("{name}.pdf")));
        }
        let parts_dir = out("parts");
        std::fs::create_dir_all(&parts_dir).unwrap();
        for part in split_document(open().id, r#"{"kind":"single"}"#.into(), parts_dir).unwrap() {
            still_locked(&part);
        }
        // 가리기 안전 저장
        let d = open();
        edit::add_mask(d.id, d.pages[0].id, edit::EditRect { x: 0.1, y: 0.1, w: 0.2, h: 0.05 }).unwrap();
        assert!(edit::save_edit(d.id, out("masked.pdf"), None, false, true, false).unwrap().ok);
        still_locked(&out("masked.pdf"));
        // 암호 해제는 풀려야 한다
        edit::save_edit(open().id, out("open.pdf"), None, false, false, true).unwrap();
        assert!(doc::open_pdf(out("open.pdf"), None).doc.is_some());
        // OCR 적용(앱 안 복사본 교체)
        let copy = out("copy.pdf");
        std::fs::copy(&locked, &copy).unwrap();
        let d = doc::open_pdf(copy.clone(), Some("1234".into())).doc.unwrap();
        let page = d.pages.last().unwrap().id;
        ocr::apply_ocr(d.id, vec![ocr::OcrPage { page_id: page, lines: vec![ocr::OcrLine { text: "인식".into(), x: 0.1, y: 0.1, w: 0.2, h: 0.05 }] }]).unwrap();
        ocr::write_ocr_into(d.id, copy.clone(), Some("1234".into())).unwrap();
        still_locked(&copy);
        std::fs::remove_dir_all(&tmp).ok();
    }
}
