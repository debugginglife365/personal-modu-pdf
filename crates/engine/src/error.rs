//! 엔진 오류. UI에는 `{code, message, detail}`로 전달된다(docs/API.md §0).
use serde::Serialize;

#[derive(Debug, Clone, Serialize, thiserror::Error)]
#[error("{code}: {message}")]
pub struct Error {
    pub code: &'static str,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Error { code, message: message.into(), detail: None }
    }
    pub fn with_detail(mut self, d: impl Into<String>) -> Self {
        self.detail = Some(d.into());
        self
    }
    pub fn invalid(m: impl Into<String>) -> Self {
        Self::new("INVALID_ARG", m)
    }
    pub fn internal(m: impl Into<String>) -> Self {
        Self::new("INTERNAL", m)
    }
    pub fn io(e: impl std::fmt::Display) -> Self {
        Self::new("IO", format!("파일을 읽거나 쓰지 못했습니다: {e}"))
    }
    pub fn no_doc(id: u32) -> Self {
        Self::new("NO_SUCH_DOC", format!("열려 있지 않은 문서입니다({id})"))
    }
    pub fn no_page(id: u64) -> Self {
        Self::new("NO_SUCH_PAGE", format!("없는 쪽입니다({id})"))
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        if e.kind() == std::io::ErrorKind::NotFound {
            Error::new("FILE_NOT_FOUND", "파일을 찾을 수 없습니다")
        } else {
            Error::io(e)
        }
    }
}

impl From<pdfium_render::prelude::PdfiumError> for Error {
    fn from(e: pdfium_render::prelude::PdfiumError) -> Self {
        use pdfium_render::prelude::*;
        if let PdfiumError::PdfiumLibraryInternalError(kind) = &e {
            return match kind {
                PdfiumInternalError::PasswordError => {
                    Error::new("PASSWORD_REQUIRED", "암호가 필요한 PDF입니다")
                }
                PdfiumInternalError::FileError => Error::new("FILE_NOT_FOUND", "파일을 열 수 없습니다"),
                PdfiumInternalError::SecurityError => Error::new(
                    "UNSUPPORTED_SECURITY",
                    "이 PDF는 지원하지 않는 보안(암호화) 방식을 씁니다. 문서 보안 프로그램이 건 것일 수 있습니다",
                ),
                PdfiumInternalError::FormatError => {
                    Error::new("CORRUPT", "PDF 형식이 손상되어 열 수 없습니다")
                }
                _ => Error::internal(format!("PDF 엔진 오류: {e:?}")),
            };
        }
        Error::internal(format!("PDF 엔진 오류: {e:?}"))
    }
}

impl From<image::ImageError> for Error {
    fn from(e: image::ImageError) -> Self {
        Error::invalid(format!("이미지를 처리하지 못했습니다: {e}"))
    }
}
