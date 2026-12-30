//! 설치된 MS Office를 COM으로 직접 불러 변환한다(스크립트·PowerShell 없음). Windows 전용.
#[cfg(not(target_os = "linux"))]
use crate::error::{Error, Result};
use std::path::Path;
#[cfg(not(target_os = "linux"))]
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Word,
    PowerPoint,
}

/// 확장자로 어느 프로그램이 여는지 고른다
pub fn kind_of(path: &Path) -> Option<Kind> {
    match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "doc" | "docx" | "rtf" => Some(Kind::Word),
        "ppt" | "pptx" => Some(Kind::PowerPoint),
        _ => None,
    }
}

#[cfg(target_os = "linux")]
mod imp {
    pub use crate::linux::{images_to_pptx, pdf_to_docx, to_pdf};
}

#[cfg(not(any(windows, target_os = "linux")))]
mod imp {
    use super::*;
    fn no() -> Error {
        Error::invalid("MS Office 변환은 Windows에서만 됩니다")
    }
    pub fn to_pdf(_: &Path, _: &Path) -> Result<()> {
        Err(no())
    }
    pub fn pdf_to_docx(_: &Path, _: &Path) -> Result<()> {
        Err(no())
    }
    pub fn images_to_pptx(_: &[PathBuf], _: (f32, f32), _: &[(f32, f32)], _: &Path) -> Result<()> {
        Err(no())
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::mem::ManuallyDrop;
    use windows::core::{BSTR, GUID, HSTRING, PCWSTR};
    use windows::Win32::System::Com::*;
    use windows::Win32::System::Registry::*;
    use windows::Win32::System::Variant::VARIANT;

    const LOCALE: u32 = 0x0400;

    struct Obj(IDispatch);

    fn fail(what: &str, e: impl std::fmt::Display) -> Error {
        Error::internal(format!("MS Office 작업에 실패했습니다({what}): {e}"))
    }

    impl Obj {
        fn create(progid: &str, app: &str) -> Result<Obj> {
            unsafe {
                let clsid = CLSIDFromProgID(&HSTRING::from(progid)).map_err(|_| Error::invalid(format!("이 PC에서 {app}를 찾지 못했습니다")))?;
                Ok(Obj(CoCreateInstance(&clsid, None, CLSCTX_LOCAL_SERVER).map_err(|e| fail(app, e))?))
            }
        }

        fn invoke(&self, name: &str, flags: DISPATCH_FLAGS, mut args: Vec<VARIANT>) -> Result<VARIANT> {
            unsafe {
                let wide = HSTRING::from(name);
                let names = [PCWSTR(wide.as_ptr())];
                let mut id = 0i32;
                self.0.GetIDsOfNames(&GUID::zeroed(), names.as_ptr(), 1, LOCALE, &mut id).map_err(|e| fail(name, e))?;
                args.reverse(); // COM은 인자를 뒤에서부터 받는다
                let mut put = -3i32; // DISPID_PROPERTYPUT
                let is_put = flags == DISPATCH_PROPERTYPUT;
                let params = DISPPARAMS { rgvarg: args.as_mut_ptr(), rgdispidNamedArgs: if is_put { &mut put } else { std::ptr::null_mut() }, cArgs: args.len() as u32, cNamedArgs: is_put as u32 };
                let mut out = VARIANT::default();
                let mut ex = EXCEPINFO::default();
                self.0.Invoke(id, &GUID::zeroed(), LOCALE, flags, &params, Some(&mut out), Some(&mut ex), None).map_err(|e| {
                    let why = ManuallyDrop::into_inner(std::ptr::read(&ex.bstrDescription)).to_string();
                    fail(name, if why.is_empty() { e.to_string() } else { why })
                })?;
                Ok(out)
            }
        }

        fn get(&self, name: &str) -> Result<VARIANT> {
            self.invoke(name, DISPATCH_PROPERTYGET, vec![])
        }
        fn obj(&self, name: &str) -> Result<Obj> {
            as_obj(&self.get(name)?, name)
        }
        fn call(&self, name: &str, args: Vec<VARIANT>) -> Result<VARIANT> {
            self.invoke(name, DISPATCH_METHOD | DISPATCH_PROPERTYGET, args)
        }
        fn set(&self, name: &str, v: VARIANT) -> Result<()> {
            self.invoke(name, DISPATCH_PROPERTYPUT, vec![v]).map(|_| ())
        }
    }

    fn as_obj(v: &VARIANT, what: &str) -> Result<Obj> {
        IDispatch::try_from(v).map(Obj).map_err(|e| fail(what, e))
    }
    fn s(p: &Path) -> VARIANT {
        VARIANT::from(BSTR::from(p.to_string_lossy().as_ref()))
    }
    fn i(n: i32) -> VARIANT {
        VARIANT::from(n)
    }
    fn f(n: f32) -> VARIANT {
        VARIANT::from(n)
    }

    /// COM은 별도 스레드(STA)에서 쓴다
    fn sta<T: Send>(work: impl FnOnce() -> Result<T> + Send) -> Result<T> {
        std::thread::scope(|sc| {
            sc.spawn(|| unsafe {
                CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().map_err(|e| fail("COM", e))?;
                let r = work();
                CoUninitialize();
                r
            })
            .join()
            .unwrap_or_else(|_| Err(Error::internal("MS Office 작업이 중단됐습니다")))
        })
    }

    /// Word의 "PDF를 변환합니다" 안내창이 숨은 창에서 뜨면 멈추므로, 작업하는 동안만 끄고 원래대로 돌린다.
    struct PdfWarning {
        key: HSTRING,
        old: Option<u32>,
    }
    const VALUE: windows::core::PCWSTR = windows::core::w!("DisableConvertPdfWarning");

    impl PdfWarning {
        fn off(version: &str) -> PdfWarning {
            let key = HSTRING::from(format!("Software\\Microsoft\\Office\\{version}\\Word\\Options"));
            let mut old = 0u32;
            let mut len = 4u32;
            let one = 1u32;
            unsafe {
                let had = RegGetValueW(HKEY_CURRENT_USER, &key, VALUE, RRF_RT_REG_DWORD, None, Some(&mut old as *mut u32 as *mut _), Some(&mut len)).is_ok();
                let _ = RegSetKeyValueW(HKEY_CURRENT_USER, &key, VALUE, REG_DWORD.0, Some(&one as *const u32 as *const _), 4);
                PdfWarning { key, old: had.then_some(old) }
            }
        }
    }
    impl Drop for PdfWarning {
        fn drop(&mut self) {
            unsafe {
                let _ = match self.old {
                    Some(v) => RegSetKeyValueW(HKEY_CURRENT_USER, &self.key, VALUE, REG_DWORD.0, Some(&v as *const u32 as *const _), 4),
                    None => RegDeleteKeyValueW(HKEY_CURRENT_USER, &self.key, VALUE),
                };
            }
        }
    }

    fn word(input: &Path, output: &Path, format: i32) -> Result<()> {
        sta(|| {
            let app = Obj::create("Word.Application", "Microsoft Word")?;
            let _ = app.set("Visible", VARIANT::from(false));
            let _ = app.set("DisplayAlerts", i(0));
            let _ = app.set("AutomationSecurity", i(3)); // 매크로 실행 안 함
            let _warn = PdfWarning::off("16.0"); // Office 2016 이후(Microsoft 365 포함)는 모두 16.0
            let docs = app.obj("Documents")?;
            // FileName, ConfirmConversions, ReadOnly, AddToRecentFiles
            let r = docs.call("Open", vec![s(input), VARIANT::from(false), VARIANT::from(true), VARIANT::from(false)]).and_then(|v| {
                let doc = as_obj(&v, "Open")?;
                let saved = doc.call("SaveAs2", vec![s(output), i(format)]);
                let _ = doc.call("Close", vec![i(0)]);
                saved.map(|_| ())
            });
            // 사용자가 쓰던 Word에 붙었다면 닫지 않는다
            if docs.get("Count").ok().and_then(|v| i32::try_from(&v).ok()) == Some(0) {
                let _ = app.call("Quit", vec![i(0)]);
            }
            r
        })
    }

    /// PowerPoint는 한 번에 하나만 떠서, 사용자가 열어 둔 것이 있으면 끝내지 않는다
    fn powerpoint(work: impl FnOnce(&Obj) -> Result<()> + Send) -> Result<()> {
        sta(|| {
            let app = Obj::create("PowerPoint.Application", "Microsoft PowerPoint")?;
            let _ = app.set("AutomationSecurity", i(3));
            let all = app.obj("Presentations")?;
            let r = work(&all);
            if all.get("Count").ok().and_then(|v| i32::try_from(&v).ok()) == Some(0) {
                let _ = app.call("Quit", vec![]);
            }
            r
        })
    }

    pub fn to_pdf(input: &Path, output: &Path) -> Result<()> {
        match kind_of(input) {
            Some(Kind::Word) => word(input, output, 17), // wdFormatPDF
            Some(Kind::PowerPoint) => powerpoint(|all| {
                // FileName, ReadOnly, Untitled, WithWindow
                let p = as_obj(&all.call("Open", vec![s(input), i(-1), i(0), i(0)])?, "Open")?;
                let r = p.call("SaveAs", vec![s(output), i(32)]); // ppSaveAsPDF
                let _ = p.call("Close", vec![]);
                r.map(|_| ())
            }),
            None => Err(Error::invalid("Word·PowerPoint 파일만 바꿀 수 있습니다")),
        }
    }

    pub fn pdf_to_docx(input: &Path, output: &Path) -> Result<()> {
        word(input, output, 16) // wdFormatDocumentDefault(docx)
    }

    /// 쪽 그림을 한 장에 하나씩 넣는다. 크기가 다른 쪽은 비율을 지켜 가운데 맞춘다.
    pub fn images_to_pptx(images: &[PathBuf], slide: (f32, f32), sizes: &[(f32, f32)], output: &Path) -> Result<()> {
        powerpoint(|all| {
            let p = as_obj(&all.call("Add", vec![i(0)])?, "Add")?;
            let r = (|| {
                // PowerPoint의 쪽 크기 한계(72~4032pt)
                let k = (4032.0 / slide.0.max(slide.1)).min(1.0).max(72.0 / slide.0.min(slide.1));
                let (sw, sh) = (slide.0 * k, slide.1 * k);
                let setup = p.obj("PageSetup")?;
                setup.set("SlideWidth", f(sw))?;
                setup.set("SlideHeight", f(sh))?;
                let slides = p.obj("Slides")?;
                for (n, (img, (w, h))) in images.iter().zip(sizes).enumerate() {
                    let sl = as_obj(&slides.call("Add", vec![i(n as i32 + 1), i(12)])?, "Add")?; // ppLayoutBlank
                    let z = (sw / w).min(sh / h);
                    let (w, h) = (w * z, h * z);
                    sl.obj("Shapes")?.call("AddPicture", vec![s(img), i(0), i(-1), f((sw - w) / 2.0), f((sh - h) / 2.0), f(w), f(h)])?;
                }
                p.call("SaveAs", vec![s(output), i(24)]).map(|_| ()) // ppSaveAsOpenXMLPresentation
            })();
            let _ = p.set("Saved", i(-1));
            let _ = p.call("Close", vec![]);
            r
        })
    }
}

pub use imp::{images_to_pptx, pdf_to_docx, to_pdf};

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn kinds() {
        assert_eq!(kind_of(Path::new("a.DOCX")), Some(Kind::Word));
        assert_eq!(kind_of(Path::new("b.ppt")), Some(Kind::PowerPoint));
        assert_eq!(kind_of(Path::new("c.pdf")), None);
    }
}
