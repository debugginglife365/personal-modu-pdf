//! ModuPDF 엔진: 100% 로컬 PDF 처리 (PDFium + qpdf). UI와 무관하며 단위·통합 시험이 가능하다.
pub mod batch;
pub mod clip;
pub mod compat;
pub mod compare;
pub mod compose;
pub mod netproxy;
pub mod office;
pub mod diag;
pub mod deskew;
pub mod docmgmt;
pub mod error;
pub mod fonts;
pub mod imagepdf;
pub mod mask;
pub mod net;
pub mod ocr;
pub mod qpdf;
pub mod pagetools;
pub mod pii;
pub mod pyfix;
pub mod render;
pub mod rt;
pub mod save;
pub mod session;
pub mod settings;
pub mod split;
pub mod table;
pub mod text;
pub mod tools;
#[doc(hidden)]
pub mod testutil;
pub mod types;
pub mod vault;
#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "linux")]
mod pptx;
#[cfg(windows)]
pub mod winocr;

pub use error::{Error, Result};
pub use session::Session;
