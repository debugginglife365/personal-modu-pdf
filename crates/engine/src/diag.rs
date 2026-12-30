//! 열기 실패 진단과 환경 점검. "왜 안 열리는지"를 구분해서 보여 주기 위한 모듈(docs/API.md §16).
//! - `probe`: 파일 맨 앞·뒤를 살펴 PDF인지, 앞에 다른 데이터가 붙었는지, 문서 보안으로 보이는지 판단한다.
//! - `cheap_repair`: 외부 프로그램(qpdf) 없이 앞뒤 쓰레기 데이터를 잘라낸다.
//! - `self_check`: PDF 엔진·복구 도구·임시 폴더·데이터 폴더가 실제로 동작하는지 점검한다.
use crate::error::Error;
use serde::Serialize;
use std::path::Path;

/// PDF 머리글을 찾는 범위. pdfium은 앞 1024바이트 안에서만 찾는다.
const HEADER_SCAN: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct Probe {
    pub size: usize,
    /// 맨 앞 16바이트(16진수)
    pub head_hex: String,
    /// 맨 앞 48바이트 중 읽을 수 있는 글자(나머지는 .)
    pub head_text: String,
    /// 앞쪽에서 읽을 수 있는 문자열 조각(보안 제품 이름 등을 알아보는 용도)
    pub strings: Vec<String>,
    /// `%PDF-`가 처음 나오는 위치
    pub header_at: Option<usize>,
    /// `%%EOF`가 마지막으로 나오는 위치
    pub eof_at: Option<usize>,
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

fn rfind(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).rposition(|w| w == needle)
}

pub fn probe(b: &[u8]) -> Probe {
    let head = &b[..b.len().min(48)];
    let head_hex = b[..b.len().min(16)].iter().map(|x| format!("{x:02x}")).collect::<Vec<_>>().join(" ");
    let head_text: String = head.iter().map(|&c| if (0x20..0x7f).contains(&c) { c as char } else { '.' }).collect();
    let mut strings = vec![];
    let mut cur = String::new();
    for &c in &b[..b.len().min(512)] {
        if (0x20..0x7f).contains(&c) {
            cur.push(c as char);
        } else {
            if cur.len() >= 5 && strings.len() < 3 {
                strings.push(cur.chars().take(24).collect());
            }
            cur.clear();
        }
    }
    if cur.len() >= 5 && strings.len() < 3 {
        strings.push(cur.chars().take(24).collect());
    }
    Probe {
        size: b.len(),
        head_hex,
        head_text,
        strings,
        header_at: find(&b[..b.len().min(HEADER_SCAN)], b"%PDF-"),
        eof_at: rfind(b, b"%%EOF"),
    }
}

impl Probe {
    /// 사람이 읽는 한 줄 요약들(복사해서 전달하기 좋게 짧게)
    pub fn describe(&self) -> String {
        let mut v = vec![format!("파일 크기 {} 바이트", self.size), format!("맨 앞 16바이트 {}", self.head_hex), format!("맨 앞 글자 [{}]", self.head_text)];
        match self.header_at {
            Some(0) => v.push("PDF 머리글(%PDF-): 맨 앞에 있음".into()),
            Some(n) => v.push(format!("PDF 머리글(%PDF-): 맨 앞이 아니라 {n}바이트 뒤에 있음")),
            None => v.push("PDF 머리글(%PDF-): 없음".into()),
        }
        match self.eof_at {
            Some(n) if n + 5 + 64 >= self.size => v.push("끝 표시(%%EOF): 파일 끝에 있음".into()),
            Some(n) => v.push(format!("끝 표시(%%EOF): 끝에서 {}바이트 앞에 있음(뒤에 다른 데이터)", self.size - n - 5)),
            None => v.push("끝 표시(%%EOF): 없음(파일이 잘렸을 수 있음)".into()),
        }
        if !self.strings.is_empty() {
            v.push(format!("앞쪽 문자열 {}", self.strings.iter().map(|s| format!("\"{s}\"")).collect::<Vec<_>>().join(", ")));
        }
        v.join(" · ")
    }

    /// PDF가 아닌 것 같은지(머리글이 파일 어디에도 없음)
    pub fn not_pdf(&self) -> bool {
        self.header_at.is_none()
    }
}

/// PDF가 아닐 때 사용자에게 보여 줄 오류
pub fn not_pdf_error(p: &Probe) -> Error {
    let hay = format!("{} {}", p.head_text, p.strings.join(" ")).to_ascii_uppercase();
    let known = ["NASCA", "FASOO", "MARKANY", "SOFTCAMP"].iter().find(|k| hay.contains(**k)).copied();
    let msg = match known {
        Some(k) => format!("이 파일은 문서 보안({k} 등)으로 암호화돼 있어 열 수 없습니다. 보안이 풀린 파일로 여세요."),
        None => "이 파일은 PDF 형식으로 읽을 수 없습니다. 파일 맨 앞에 PDF 표시가 없습니다. 문서 보안으로 암호화된 파일이거나 PDF가 아닌 파일일 수 있습니다.".to_string(),
    };
    Error::new("NOT_PDF", msg).with_detail(p.describe())
}

/// 외부 프로그램 없이 앞뒤 쓰레기 데이터를 잘라 본다. 바꿀 것이 없으면 None.
pub fn cheap_repair(b: &[u8]) -> Option<Vec<u8>> {
    let start = find(&b[..b.len().min(HEADER_SCAN)], b"%PDF-")?;
    let mut end = b.len();
    if let Some(e) = rfind(b, b"%%EOF") {
        end = e + 5;
        // 줄바꿈 한 쌍까지는 남긴다
        for _ in 0..2 {
            if end < b.len() && (b[end] == b'\r' || b[end] == b'\n') {
                end += 1;
            }
        }
    }
    if start == 0 && end == b.len() {
        return None;
    }
    Some(b[start..end].to_vec())
}

#[derive(Debug, Clone, Serialize)]
pub struct CheckItem {
    pub name: String,
    pub ok: bool,
    pub detail: String,
}

fn item(name: &str, ok: bool, detail: impl Into<String>) -> CheckItem {
    CheckItem { name: name.into(), ok, detail: detail.into() }
}

/// 가장 작은 PDF 한 쪽짜리를 만든다(환경 점검용).
pub fn tiny_pdf() -> Vec<u8> {
    let objs = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] >>".to_string(),
    ];
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut offs = vec![];
    for (i, o) in objs.iter().enumerate() {
        offs.push(out.len());
        out.extend(format!("{} 0 obj\n{}\nendobj\n", i + 1, o).as_bytes());
    }
    let x = out.len();
    out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
    for o in offs {
        out.extend(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n", objs.len() + 1, x).as_bytes());
    out
}

/// 환경 점검. `data_dir`은 설정·서명 보관함이 저장되는 폴더.
pub fn self_check(data_dir: Option<&Path>) -> Vec<CheckItem> {
    let mut v = vec![];
    // 실행 파일 위치(보안 프로그램 허용 목록에 등록할 때 필요)
    match std::env::current_exe() {
        Ok(p) => v.push(item("앱 실행 파일", true, p.display().to_string())),
        Err(e) => v.push(item("앱 실행 파일", false, e.to_string())),
    }
    // PDF 엔진
    match crate::rt::pdfium() {
        Ok(pdf) => {
            v.push(item("PDF 엔진(pdfium) 불러오기", true, crate::rt::loaded_path().unwrap_or_else(|| "불러옴".into())));
            let bytes = tiny_pdf();
            match pdf.load_pdf_from_byte_vec(bytes.clone(), None) {
                Ok(doc) => {
                    let pages = doc.pages().len();
                    let rendered = match doc.pages().get(0) {
                        Ok(p) => p.render_with_config(&pdfium_render::prelude::PdfRenderConfig::new().set_target_width(50)).is_ok(),
                        Err(_) => false,
                    };
                    v.push(item("내장 샘플 PDF 열기·그리기", pages == 1 && rendered, format!("쪽 수 {pages}, 그리기 {}", if rendered { "성공" } else { "실패" })));
                }
                Err(e) => v.push(item("내장 샘플 PDF 열기·그리기", false, format!("{e:?}"))),
            }
        }
        Err(e) => v.push(item("PDF 엔진(pdfium) 불러오기", false, format!("{} {}", e.message, e.detail.unwrap_or_default()))),
    }
    // 복구 도구
    match crate::qpdf::find() {
        None => v.push(item("복구 도구(qpdf) 위치", false, "설치 폴더에서 찾지 못했습니다")),
        Some(p) => {
            v.push(item("복구 도구(qpdf) 위치", true, p.display().to_string()));
            match crate::qpdf::run_version(&p) {
                Ok(ver) => v.push(item("복구 도구(qpdf) 실행", true, ver)),
                Err(e) => v.push(item("복구 도구(qpdf) 실행", false, format!("{e} — 보안 프로그램이 실행을 막았을 수 있습니다"))),
            }
        }
    }
    // 호환 열기(pypdf): PDF 엔진과 qpdf가 모두 못 여는 스캐너·복합기 PDF를 위한 마지막 단계
    match crate::pyfix::find() {
        None => v.push(item("호환 열기(pypdf) 위치", false, "설치 폴더에서 찾지 못했습니다(일부 스캐너 PDF용 보조 수단이라 없어도 일반 PDF는 열립니다)")),
        Some((py, _)) => match crate::pyfix::version() {
            Ok(ver) => v.push(item("호환 열기(pypdf) 실행", true, format!("{ver} · {}", py.display()))),
            Err(e) => v.push(item("호환 열기(pypdf) 실행", false, format!("{} — {e}", py.display()))),
        },
    }
    // Python 보조 읽기: 이 프로세스에 제공된 바이트를 읽는 보조 수단
    match crate::compat::find() {
        None if !cfg!(windows) => {}
        None => v.push(item("Python 보조 읽기 위치", false, "설치 폴더에서 찾지 못했습니다(일반 PDF에는 필요하지 않음)")),
        Some((py, _)) => {
            let f = std::env::temp_dir().join(format!("modupdf-compat-check-{}.txt", std::process::id()));
            let r = std::fs::write(&f, b"ok").map_err(|e| e.to_string()).and_then(|_| crate::compat::read_via_python(&f));
            let _ = std::fs::remove_file(&f);
            v.push(match r {
                Ok(b) if b == b"ok" => item("Python 보조 읽기 실행", true, py.display().to_string()),
                Ok(_) => item("Python 보조 읽기 실행", false, format!("{} — 읽은 내용이 다릅니다", py.display())),
                Err(e) => item("Python 보조 읽기 실행", false, format!("{} — {e}", py.display())),
            });
        }
    }
    // 임시 폴더 쓰기
    let tmp = std::env::temp_dir();
    let tp = tmp.join(format!("modupdf-check-{}.tmp", std::process::id()));
    let t = std::fs::write(&tp, b"ok").and_then(|_| std::fs::read(&tp)).map(|b| b == b"ok");
    let _ = std::fs::remove_file(&tp);
    v.push(match t {
        Ok(true) => item("임시 폴더 읽기·쓰기", true, tmp.display().to_string()),
        Ok(false) => item("임시 폴더 읽기·쓰기", false, "읽은 내용이 다릅니다"),
        Err(e) => item("임시 폴더 읽기·쓰기", false, format!("{} — {e}", tmp.display())),
    });
    // 데이터 폴더 쓰기
    if let Some(d) = data_dir {
        let r = std::fs::create_dir_all(d).and_then(|_| {
            let p = d.join(".check");
            std::fs::write(&p, b"ok")?;
            std::fs::remove_file(&p)
        });
        v.push(match r {
            Ok(()) => item("데이터 폴더 쓰기(설정·서명)", true, d.display().to_string()),
            Err(e) => item("데이터 폴더 쓰기(설정·서명)", false, format!("{} — {e}", d.display())),
        });
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probe_plain_pdf() {
        let b = tiny_pdf();
        let p = probe(&b);
        assert_eq!(p.header_at, Some(0));
        assert!(!p.not_pdf());
        assert!(p.describe().contains("맨 앞에 있음"));
        assert!(cheap_repair(&b).is_none());
    }

    #[test]
    fn probe_protected_header() {
        let mut b = b"<FASOO SECURE FILE>\x00\x01\x02\x03".to_vec();
        b.extend(std::iter::repeat(0xA7u8).take(4000));
        let p = probe(&b);
        assert!(p.not_pdf());
        assert!(p.describe().contains("없음"));
        assert!(p.strings.iter().any(|s| s.contains("FASOO")));
        let e = not_pdf_error(&p);
        assert_eq!(e.code, "NOT_PDF");
        assert!(e.detail.unwrap().contains("FASOO"));
    }

    #[test]
    fn cheap_repair_cuts_prefix_and_suffix() {
        let pdf = tiny_pdf();
        let mut b = vec![0x1bu8; 3000];
        b.extend(&pdf);
        b.extend(vec![0u8; 5000]);
        let p = probe(&b);
        assert_eq!(p.header_at, Some(3000));
        let fixed = cheap_repair(&b).unwrap();
        assert!(fixed.starts_with(b"%PDF-"));
        assert!(fixed.len() <= pdf.len() + 2);
        assert_eq!(probe(&fixed).header_at, Some(0));
    }

    #[test]
    fn truncated_reports_missing_eof() {
        let pdf = tiny_pdf();
        let p = probe(&pdf[..pdf.len() - 40]);
        assert!(p.eof_at.is_none());
        assert!(p.describe().contains("잘렸을 수"));
    }
}
