//! Linux에서 Windows 전용 기능을 대신하는 것: Tesseract(글자 인식), 로그인 키링(서명 보관함 열쇠), LibreOffice(문서 변환).
use crate::error::{Error, Result};
use crate::ocr::{OcrEngine, Recognized};
use crate::qpdf::TempFile;
use crate::types::{Rect, Word};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub use crate::pptx::images_to_pptx;

// ---------------------------------------------------------------- Tesseract

pub struct TesseractOcr {
    lang: String,
}

impl TesseractOcr {
    fn langs(lang: &str) -> String {
        match lang {
            "ko" | "ko-KR" | "kor" => "kor+eng".into(),
            "en" | "en-US" | "eng" => "eng".into(),
            other => other.into(),
        }
    }

    pub fn probe(lang: &str) -> Result<()> {
        let out = Command::new("tesseract").arg("--list-langs").stdin(Stdio::null()).output().map_err(|_| Error::new("OCR_UNAVAILABLE", "Tesseract가 없습니다. sudo apt install tesseract-ocr tesseract-ocr-kor 로 설치하세요"))?;
        let have = String::from_utf8_lossy(&out.stdout);
        for l in Self::langs(lang).split('+') {
            if !have.lines().any(|x| x.trim() == l) {
                return Err(Error::new("OCR_LANG_MISSING", format!("Tesseract 언어 자료({l})가 없습니다. sudo apt install tesseract-ocr-{l} 로 설치하세요")));
            }
        }
        Ok(())
    }

    pub fn new(lang: &str) -> Result<Self> {
        Self::probe(lang)?;
        Ok(TesseractOcr { lang: Self::langs(lang) })
    }
}

/// `tesseract ... tsv` 결과에서 단어와 줄 글을 뽑는다. 좌표는 이미지 크기로 나눠 0~1로 만든다.
pub fn parse_tsv(tsv: &str, w: u32, h: u32) -> Recognized {
    let (mut words, mut text, mut last) = (vec![], String::new(), None);
    let (w, h) = (w.max(1) as f32, h.max(1) as f32);
    for row in tsv.lines().skip(1) {
        let c: Vec<&str> = row.split('\t').collect();
        if c.len() < 12 || c[0] != "5" || c[11].trim().is_empty() {
            continue;
        }
        let n = |i: usize| c[i].parse::<f32>().unwrap_or(0.0);
        let key = (c[2].to_string(), c[3].to_string(), c[4].to_string());
        if let Some(prev) = &last {
            text.push(if *prev == key { ' ' } else { '\n' });
        }
        last = Some(key);
        text.push_str(c[11].trim());
        words.push(Word { t: c[11].trim().to_string(), rect: Rect::new(n(6) / w, n(7) / h, n(8) / w, n(9) / h) });
    }
    Recognized { text, words: Some(words) }
}

impl OcrEngine for TesseractOcr {
    fn name(&self) -> &'static str {
        "windows" // 화면·설정에서 쓰는 '내장 OCR' 식별자
    }

    fn recognize(&self, jpeg: &[u8], w: u32, h: u32) -> Result<Recognized> {
        let fail = || Error::new("OCR_UNAVAILABLE", "Tesseract 실행에 실패했습니다");
        // 그림은 표준 입력으로 넘겨 디스크에 남기지 않는다
        let mut child = Command::new("tesseract")
            .args(["stdin", "stdout", "-l", &self.lang, "tsv"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| fail())?;
        child.stdin.take().ok_or_else(fail)?.write_all(jpeg).map_err(|_| fail())?;
        let out = child.wait_with_output().map_err(|_| fail())?;
        if !out.status.success() {
            return Err(fail());
        }
        Ok(parse_tsv(&String::from_utf8_lossy(&out.stdout), w, h))
    }
}

// ---------------------------------------------------------------- 로그인 키링

/// 열쇠는 로그인 키링(GNOME Keyring 등 Secret Service)에 두고, 보관함 파일은 그 열쇠로 AES-256-GCM 암호화한다.
#[derive(Default)]
pub struct Keyring {
    lock: std::sync::Mutex<()>,
}

const APP: &str = "app.modupdf.desktop.vault";

impl Keyring {
    fn key(&self, create: bool) -> Result<Vec<u8>> {
        use secret_service::{blocking::SecretService, EncryptionType};
        let fail = |e: secret_service::Error| Error::new("IO", format!("로그인 키링을 쓰지 못했습니다 ({e})"));
        let _one = self.lock.lock().map_err(|_| Error::internal("키링 잠금 오류"))?;
        let ss = SecretService::connect(EncryptionType::Dh).map_err(fail)?;
        let col = ss.get_default_collection().map_err(fail)?;
        if col.is_locked().map_err(fail)? {
            col.unlock().map_err(fail)?;
        }
        let attrs = std::collections::HashMap::from([("application", APP)]);
        if let Some(item) = col.search_items(attrs.clone()).map_err(fail)?.first() {
            if item.is_locked().map_err(fail)? {
                item.unlock().map_err(fail)?;
            }
            return item.get_secret().map_err(fail);
        }
        if !create {
            return Err(Error::new("IO", "로그인 키링에서 서명 보관함 열쇠를 찾지 못했습니다. 다른 계정·PC에서 만든 항목일 수 있습니다"));
        }
        let mut k = vec![0u8; 32];
        getrandom::fill(&mut k).map_err(|e| Error::new("IO", e.to_string()))?;
        col.create_item("모두의 PDF 서명 보관함", attrs, &k, false, "application/octet-stream").map_err(fail)?;
        Ok(k)
    }

    fn cipher(&self, create: bool) -> Result<aes_gcm::Aes256Gcm> {
        use aes_gcm::KeyInit;
        aes_gcm::Aes256Gcm::new_from_slice(&self.key(create)?).map_err(|_| Error::new("IO", "로그인 키링의 열쇠가 올바르지 않습니다"))
    }
}

impl crate::vault::SecretStore for Keyring {
    fn protect(&self, plain: &[u8]) -> Result<Vec<u8>> {
        use aes_gcm::aead::Aead;
        let mut nonce = [0u8; 12];
        getrandom::fill(&mut nonce).map_err(|e| Error::new("IO", e.to_string()))?;
        let body = self.cipher(true)?.encrypt(&nonce.into(), plain).map_err(|_| Error::new("IO", "서명 보관함 암호화에 실패했습니다"))?;
        Ok([&nonce[..], &body].concat())
    }
    fn unprotect(&self, enc: &[u8]) -> Result<Vec<u8>> {
        use aes_gcm::aead::Aead;
        let bad = || Error::new("IO", "서명 보관함을 풀지 못했습니다. 다른 계정·PC에서 만든 항목일 수 있습니다");
        if enc.len() < 12 {
            return Err(bad());
        }
        self.cipher(false)?.decrypt(aes_gcm::Nonce::from_slice(&enc[..12]), &enc[12..]).map_err(|_| bad())
    }
    /// 키링 서비스가 있을 때만 저장을 허용한다(잠금 해제는 실제로 쓸 때 묻는다)
    fn is_real(&self) -> bool {
        use secret_service::{blocking::SecretService, EncryptionType};
        SecretService::connect(EncryptionType::Dh).is_ok_and(|ss| ss.get_default_collection().is_ok())
    }
}

// ---------------------------------------------------------------- LibreOffice

fn soffice() -> Result<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::iter::once(PathBuf::from("/usr/bin"))
        .chain(std::env::split_paths(&path))
        .map(|d| d.join("soffice"))
        .find(|p| p.is_file())
        .ok_or_else(|| Error::invalid("LibreOffice가 필요합니다. sudo apt install libreoffice-writer libreoffice-impress 로 설치하세요"))
}

/// 임시 작업 폴더(끝나면 통째로 지운다). 사용자의 LibreOffice 설정은 건드리지 않는다.
struct Work(TempFile);
impl Drop for Work {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(self.0.path());
    }
}

fn convert(input: &Path, output: &Path, target: &str, ext: &str, infilter: Option<&str>) -> Result<()> {
    const TIMEOUT: Duration = Duration::from_secs(300);
    let bin = soffice()?;
    let work = Work(TempFile::new("office"));
    let dir = work.0.path();
    std::fs::create_dir_all(dir.join("out"))?;
    let mut c = Command::new(bin);
    c.arg(format!("-env:UserInstallation=file://{}", dir.join("profile").display())).args(["--headless", "--norestore", "--nolockcheck"]);
    if let Some(f) = infilter {
        c.arg(format!("--infilter={f}"));
    }
    c.arg("--convert-to").arg(target).arg("--outdir").arg(dir.join("out")).arg(input).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    let mut child = c.spawn().map_err(|e| Error::internal(format!("LibreOffice를 실행하지 못했습니다: {e}")))?;
    let t0 = Instant::now();
    while child.try_wait().map_err(Error::io)?.is_none() {
        if t0.elapsed() > TIMEOUT {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Error::internal("LibreOffice 변환이 시간 안에 끝나지 않았습니다"));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    // soffice는 "<입력 이름>.<확장자>"로 만든다
    let mut name = input.file_stem().unwrap_or_default().to_os_string();
    name.push(format!(".{ext}"));
    let made = dir.join("out").join(name);
    if !made.is_file() {
        return Err(Error::internal("LibreOffice가 결과를 만들지 못했습니다. 파일이 열리는지, Writer·Impress가 설치돼 있는지 확인하세요"));
    }
    std::fs::copy(made, output)?;
    Ok(())
}

pub fn to_pdf(input: &Path, output: &Path) -> Result<()> {
    if crate::office::kind_of(input).is_none() {
        return Err(Error::invalid("Word·PowerPoint 파일만 바꿀 수 있습니다"));
    }
    convert(input, output, "pdf", "pdf", None)
}

pub fn pdf_to_docx(input: &Path, output: &Path) -> Result<()> {
    convert(input, output, "docx:MS Word 2007 XML", "docx", Some("writer_pdf_import"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::SecretStore;

    #[test]
    fn tsv_words_and_lines() {
        let t = "level\tpage\tblock\tpar\tline\tword\tleft\ttop\twidth\theight\tconf\ttext\n4\t1\t1\t1\t1\t0\t0\t0\t10\t10\t-1\t\n5\t1\t1\t1\t1\t1\t10\t20\t30\t10\t95\t안녕\n5\t1\t1\t1\t1\t2\t50\t20\t30\t10\t95\tPDF\n5\t1\t1\t1\t2\t1\t10\t40\t30\t10\t95\t둘째";
        let r = parse_tsv(t, 100, 100);
        assert_eq!(r.text, "안녕 PDF\n둘째");
        assert_eq!(r.words.unwrap()[0].rect.x, 0.1);
    }

    /// 실제 키링이 필요해 시험 환경(별도 D-Bus 세션 + 임시 HOME)에서만 돌린다
    #[test]
    fn keyring_round_trip() {
        if std::env::var_os("MODUPDF_TEST_KEYRING").is_none() {
            return;
        }
        let k = Keyring::default();
        assert!(k.is_real());
        let enc = k.protect(b"secret signature").unwrap();
        assert!(!enc.windows(6).any(|w| w == b"secret"));
        assert_eq!(Keyring::default().unprotect(&enc).unwrap(), b"secret signature");
        let mut bad = enc.clone();
        *bad.last_mut().unwrap() ^= 1;
        assert!(k.unprotect(&bad).is_err());
    }
}
