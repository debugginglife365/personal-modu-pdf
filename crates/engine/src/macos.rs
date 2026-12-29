//! macOS 기본 기능: Vision(글자 인식), PDFKit(안 열리는 PDF 다시 쓰기), 키체인(서명 보관함 열쇠).
use crate::error::{Error, Result};
use crate::ocr::{OcrEngine, Recognized};
use crate::types::{Rect, Word};
use objc2::rc::{autoreleasepool, Retained};
use objc2::{msg_send, AnyThread};
use objc2_foundation::{NSArray, NSData, NSDictionary, NSError, NSRange, NSString};
use objc2_vision::{VNImageRequestHandler, VNRecognizeTextRequest, VNRectangleObservation, VNRequest, VNRequestTextRecognitionLevel};

// ---------------------------------------------------------------- Vision

pub struct VisionOcr {
    lang: String,
}

impl VisionOcr {
    pub fn new(lang: String) -> Self {
        let lang = match lang.as_str() {
            "ko" => "ko-KR".into(),
            "en" => "en-US".into(),
            _ => lang,
        };
        VisionOcr { lang }
    }
}

/// Vision 좌표(0~1, 왼쪽 아래 원점)를 왼쪽 위 원점으로
fn top_left(r: &VNRectangleObservation) -> Rect {
    // SAFETY: 값을 돌려주는 속성이다
    let b = unsafe { r.boundingBox() };
    Rect::new(b.origin.x as f32, (1.0 - b.origin.y - b.size.height) as f32, b.size.width as f32, b.size.height as f32)
}

fn fail(e: Retained<NSError>) -> Error {
    Error::new("OCR_UNAVAILABLE", format!("Mac 글자 인식 오류: {} ({})", e.domain(), e.code()))
}

impl OcrEngine for VisionOcr {
    fn name(&self) -> &'static str {
        "windows" // 화면·설정에서 쓰는 '내장 OCR' 식별자
    }

    fn recognize(&self, jpeg: &[u8], _w: u32, _h: u32) -> Result<Recognized> {
        autoreleasepool(|_| {
            let req = VNRecognizeTextRequest::new();
            req.setRecognitionLevel(VNRequestTextRecognitionLevel::Accurate);
            req.setUsesLanguageCorrection(false);
            let mut langs = vec![NSString::from_str(&self.lang)];
            if self.lang != "en-US" {
                langs.push(NSString::from_str("en-US"));
            }
            req.setRecognitionLanguages(&NSArray::from_retained_slice(&langs));
            let data = NSData::with_bytes(jpeg);
            let handler = VNImageRequestHandler::initWithData_options(VNImageRequestHandler::alloc(), &data, &NSDictionary::new());
            let base: Retained<VNRequest> = Retained::into_super(Retained::into_super(req.clone()));
            handler.performRequests_error(&NSArray::from_retained_slice(&[base])).map_err(fail)?;
            let (mut lines, mut words) = (vec![], vec![]);
            for o in req.results().iter().flat_map(|r| r.iter()) {
                let Some(top) = o.topCandidates(1).firstObject() else { continue };
                let line = top.string().to_string();
                let mut utf16 = 0;
                for part in line.split(' ') {
                    let len = part.encode_utf16().count();
                    let range = NSRange::new(utf16, len);
                    utf16 += len + 1;
                    if len == 0 {
                        continue;
                    }
                    // SAFETY: 범위는 이 문자열의 UTF-16 길이 안이고, 실패하면 nil을 돌려준다
                    let found: std::result::Result<Retained<VNRectangleObservation>, Retained<NSError>> =
                        unsafe { msg_send![&*top, boundingBoxForRange: range, error: _] };
                    let rect = found.map(|f| top_left(&f)).unwrap_or_else(|_| top_left(&o));
                    words.push(Word { t: part.to_string(), rect });
                }
                lines.push(line);
            }
            Ok(Recognized { text: lines.join("\n"), words: Some(words) })
        })
    }
}

// ---------------------------------------------------------------- PDFKit

pub fn pdfkit_rewrite(bytes: &[u8], password: Option<&str>) -> std::result::Result<Vec<u8>, String> {
    use objc2_pdf_kit::PDFDocument;
    autoreleasepool(|_| {
        let data = NSData::with_bytes(bytes);
        // SAFETY: 메모리의 바이트를 읽어 새 문서를 만들고, 결과는 복사해 돌려준다
        #[allow(unused_unsafe)]
        unsafe {
            let doc = PDFDocument::initWithData(PDFDocument::alloc(), &data).ok_or("PDFKit도 이 파일을 읽지 못했습니다")?;
            if doc.isLocked() && !doc.unlockWithPassword(&NSString::from_str(password.unwrap_or(""))) {
                return Err("암호가 맞지 않습니다".to_string());
            }
            Ok(doc.dataRepresentation().ok_or("PDFKit이 파일을 다시 쓰지 못했습니다")?.to_vec())
        }
    })
}

// ---------------------------------------------------------------- 키체인

/// 열쇠는 로그인 키체인에 두고, 보관함 파일은 그 열쇠로 AES-256-GCM 암호화한다.
pub struct Keychain;

const SERVICE: &str = "app.modupdf.desktop.vault";
const ACCOUNT: &str = "key";

fn cipher(create: bool) -> Result<aes_gcm::Aes256Gcm> {
    use aes_gcm::KeyInit;
    use security_framework::passwords::{get_generic_password, set_generic_password};
    let fail = |e: security_framework::base::Error| Error::new("IO", format!("키체인을 쓰지 못했습니다 ({e})"));
    let key = match get_generic_password(SERVICE, ACCOUNT) {
        Ok(k) => k,
        // errSecItemNotFound일 때만 새로 만든다. 거부·잠김이면 기존 열쇠를 덮어쓰지 않는다
        Err(e) if create && e.code() == -25300 => {
            let mut k = vec![0u8; 32];
            getrandom::fill(&mut k).map_err(|e| Error::new("IO", e.to_string()))?;
            set_generic_password(SERVICE, ACCOUNT, &k).map_err(fail)?;
            k
        }
        Err(e) => return Err(fail(e)),
    };
    aes_gcm::Aes256Gcm::new_from_slice(&key).map_err(|_| Error::new("IO", "키체인의 열쇠가 올바르지 않습니다"))
}

impl crate::vault::SecretStore for Keychain {
    fn protect(&self, plain: &[u8]) -> Result<Vec<u8>> {
        use aes_gcm::aead::Aead;
        let mut nonce = [0u8; 12];
        getrandom::fill(&mut nonce).map_err(|e| Error::new("IO", e.to_string()))?;
        let body = cipher(true)?.encrypt(&nonce.into(), plain).map_err(|_| Error::new("IO", "서명 보관함 암호화에 실패했습니다"))?;
        Ok([&nonce[..], &body].concat())
    }
    fn unprotect(&self, enc: &[u8]) -> Result<Vec<u8>> {
        use aes_gcm::aead::Aead;
        let bad = || Error::new("IO", "서명 보관함을 풀지 못했습니다. 다른 Mac에서 만든 항목일 수 있습니다");
        if enc.len() < 12 {
            return Err(bad());
        }
        cipher(false)?.decrypt(aes_gcm::Nonce::from_slice(&enc[..12]), &enc[12..]).map_err(|_| bad())
    }
    fn is_real(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pdfkit_rewrites_a_pdf_and_rejects_garbage() {
        let src = b"%PDF-1.4\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj\n3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 200]>>endobj\ntrailer<</Root 1 0 R>>\n%%EOF";
        let out = pdfkit_rewrite(src, None).unwrap();
        assert!(out.starts_with(b"%PDF") && out.len() > 100);
        assert!(pdfkit_rewrite(b"not a pdf", None).is_err());
    }

    #[test]
    fn vision_reads_a_blank_image_without_error() {
        let mut jpg = std::io::Cursor::new(Vec::new());
        image::RgbImage::from_pixel(200, 100, image::Rgb([255, 255, 255])).write_to(&mut jpg, image::ImageFormat::Jpeg).unwrap();
        let r = VisionOcr::new("ko".into()).recognize(&jpg.into_inner(), 200, 100).unwrap();
        assert!(r.text.is_empty());
    }
}
