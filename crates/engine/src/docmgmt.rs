//! 문서 관리: 문서 정보(제목·작성자 등) 읽기·쓰기, 제목으로 파일 이름 제안.
use crate::error::{Error, Result};
use crate::rt::pdfium;
use crate::session::Session;
use crate::split::sanitize_name;
use crate::types::*;
use pdfium_render::prelude::*;

/// 이 문서의 첫 원본 파일에서 문서 정보를 읽는다
pub fn read_info(bytes: &[u8], password: Option<&str>) -> Result<DocInfo> {
    let doc = pdfium()?.load_pdf_from_byte_slice(bytes, password)?;
    let m = doc.metadata();
    let get = |t: PdfDocumentMetadataTagType| m.get(t).map(|x| x.value().to_string()).unwrap_or_default();
    Ok(DocInfo {
        title: get(PdfDocumentMetadataTagType::Title),
        author: get(PdfDocumentMetadataTagType::Author),
        subject: get(PdfDocumentMetadataTagType::Subject),
        keywords: get(PdfDocumentMetadataTagType::Keywords),
        creator: get(PdfDocumentMetadataTagType::Creator),
        producer: get(PdfDocumentMetadataTagType::Producer),
        creation_date: get(PdfDocumentMetadataTagType::CreationDate),
        mod_date: get(PdfDocumentMetadataTagType::ModificationDate),
    })
}

impl Session {
    pub fn doc_info(&self, doc: u32) -> Result<DocInfo> {
        let d = self.doc(doc)?;
        for p in &d.pages {
            if let PageSrc::Source { source, .. } = p.src {
                if let Some(s) = self.sources.get(&source) {
                    return read_info(&s.bytes, s.password.as_deref());
                }
            }
        }
        Ok(DocInfo::default())
    }

    /// 문서 제목으로 만든 파일 이름(확장자 포함). 제목이 없거나 쓸 수 없으면 None
    pub fn title_file_name(&self, doc: u32) -> Result<Option<String>> {
        let t = self.doc_info(doc)?.title;
        if t.trim().is_empty() {
            return Ok(None);
        }
        let t = sanitize_name(t.trim());
        let t: String = t.chars().take(80).collect();
        let t = t.trim().trim_matches('.').trim().to_string();
        if t.is_empty() {
            return Ok(None);
        }
        Ok(Some(format!("{t}.pdf")))
    }
}

/// PDF 문자열: ASCII는 (..), 그 밖은 UTF-16BE 16진 문자열
fn pdf_string(s: &str) -> String {
    if s.is_ascii() {
        let mut o = String::from("(");
        for c in s.chars() {
            match c {
                '\\' | '(' | ')' => {
                    o.push('\\');
                    o.push(c);
                }
                '\r' => o.push_str("\\r"),
                '\n' => o.push_str("\\n"),
                c if (c as u32) < 0x20 => o.push(' '),
                c => o.push(c),
            }
        }
        o.push(')');
        o
    } else {
        let mut o = String::from("<FEFF");
        for u in s.encode_utf16() {
            o.push_str(&format!("{u:04X}"));
        }
        o.push('>');
        o
    }
}

/// 지금 시각(UTC)을 PDF 날짜 형식으로
pub fn pdf_now() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) as i64;
    let (days, rem) = (secs.div_euclid(86400), secs.rem_euclid(86400));
    // 1970-01-01 기준 일 수를 날짜로(Howard Hinnant 방식)
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("D:{y:04}{m:02}{d:02}{:02}{:02}{:02}Z", rem / 3600, rem % 3600 / 60, rem % 60)
}

/// PDFium이 저장한 파일(고전 xref) 끝에 문서 정보를 증분 갱신으로 덧붙인다.
/// 이어서 qpdf를 거치면 이전 정보 객체는 파일에서 사라진다.
pub fn append_info(mut bytes: Vec<u8>, info: &DocInfo) -> Result<Vec<u8>> {
    let tail_start = bytes.len().saturating_sub(4096);
    let tail = String::from_utf8_lossy(&bytes[tail_start..]).to_string();
    let sx = tail.rfind("startxref").ok_or_else(|| Error::invalid("파일 끝을 읽을 수 없어 문서 정보를 넣지 못했습니다"))?;
    let prev: u64 = tail[sx + 9..].split_whitespace().next().and_then(|t| t.parse().ok()).ok_or_else(|| Error::invalid("xref 위치를 읽을 수 없습니다"))?;
    let tr = tail[..sx].rfind("trailer").ok_or_else(|| Error::invalid("이 파일은 xref 스트림 형식이라 문서 정보를 넣지 못했습니다"))?;
    let dict = &tail[tr..sx];
    let num = |key: &str| -> Option<u64> {
        let i = dict.find(key)? + key.len();
        dict[i..].trim_start().split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
    };
    let size = num("/Size").ok_or_else(|| Error::invalid("trailer에 /Size가 없습니다"))?;
    let root = {
        let i = dict.find("/Root").ok_or_else(|| Error::invalid("trailer에 /Root가 없습니다"))? + 5;
        let mut it = dict[i..].split_whitespace();
        let (a, b) = (it.next().unwrap_or("1"), it.next().unwrap_or("0"));
        format!("{a} {b} R")
    };
    let id = dict.find("/ID").and_then(|i| dict[i..].find(']').map(|j| dict[i..i + j + 1].to_string()));
    let info_obj: u64 = dict.find("/Info").and_then(|i| dict[i + 5..].split_whitespace().next().and_then(|t| t.parse().ok())).unwrap_or(size);
    let new_size = if info_obj >= size { info_obj + 1 } else { size };

    let mut body = String::new();
    let mut field = |k: &str, v: &str| {
        if !v.trim().is_empty() {
            body.push_str(&format!("/{k} {} ", pdf_string(v.trim())));
        }
    };
    field("Title", &info.title);
    field("Author", &info.author);
    field("Subject", &info.subject);
    field("Keywords", &info.keywords);
    field("Creator", &info.creator);
    field("Producer", if info.producer.trim().is_empty() { "ModuPDF" } else { &info.producer });
    let now = pdf_now();
    field("CreationDate", if info.creation_date.trim().is_empty() { &now } else { &info.creation_date });
    field("ModDate", if info.mod_date.trim().is_empty() { &now } else { &info.mod_date });

    if !bytes.ends_with(b"\n") {
        bytes.push(b'\n');
    }
    let obj_off = bytes.len();
    bytes.extend_from_slice(format!("{info_obj} 0 obj\n<< {body}>>\nendobj\n").as_bytes());
    let xref_off = bytes.len();
    let mut t = format!("xref\n{info_obj} 1\n{obj_off:010} 00000 n \ntrailer\n<< /Size {new_size} /Root {root} /Info {info_obj} 0 R /Prev {prev} ");
    if let Some(id) = id {
        t.push_str(&id);
        t.push(' ');
    }
    t.push_str(&format!(">>\nstartxref\n{xref_off}\n%%EOF\n"));
    bytes.extend_from_slice(t.as_bytes());
    Ok(bytes)
}
