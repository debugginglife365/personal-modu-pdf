//! 쪽 복사·붙여넣기.
//! 같은 창(세션) 안에서는 쪽 참조를 그대로 복제하고(가림상자·서명을 계속 고칠 수 있다),
//! 다른 창에는 Windows 클립보드에 PDF로 실어 넘긴다(디스크에 임시 파일을 남기지 않는다).
use crate::error::{Error, Result};
use crate::session::Session;
use crate::types::*;

pub struct Clip {
    pub pages: Vec<Page>,
    /// 클립보드에 쓴 직후의 순번. 같으면 그 뒤로 아무도 새로 복사하지 않은 것
    seq: Option<u32>,
}

#[derive(serde::Serialize)]
pub struct CopyResult {
    pub count: usize,
    /// 다른 창에서도 붙여 넣을 수 있는지
    pub shared: bool,
}

impl Session {
    /// `owner`는 Windows 창 핸들(다른 OS와 시험에서는 None: 클립보드를 쓰지 않는다)
    pub fn pages_copy(&mut self, id: u32, ids: &[u64], owner: Option<isize>) -> Result<CopyResult> {
        let pages = self.pages_for_save(id, Some(ids))?;
        let seq = owner.and_then(|w| {
            // 가림상자가 있는 쪽은 저장 규칙(Auto)에 따라 그림으로 굳혀서 내보낸다
            let bytes = self.clip_pdf(id, ids).ok()?;
            os::write(w, &bytes)
        });
        let r = CopyResult { count: pages.len(), shared: seq.is_some() };
        self.clip = Some(Clip { pages, seq });
        Ok(r)
    }

    /// 다른 창으로 넘길 PDF
    pub fn clip_pdf(&self, id: u32, ids: &[u64]) -> Result<Vec<u8>> {
        let opts: SaveOptions = serde_json::from_value(serde_json::json!({})).map_err(|e| Error::new("INTERNAL", e.to_string()))?;
        Ok(self.build_pdf(id, &opts, Some(ids), &|_, _| {})?.bytes)
    }

    pub fn pages_paste(&mut self, id: u32, before: Option<u64>, owner: Option<isize>) -> Result<(DocState, Vec<u64>)> {
        self.doc(id)?;
        let mine = self.clip.as_ref().map(|c| c.seq.is_some() && c.seq == os::seq()).unwrap_or(false);
        if !mine {
            if let Some(bytes) = owner.and_then(os::read) {
                return self.paste_pdf(id, before, bytes);
            }
        }
        // 클립보드에 실패했던 복사(seq 없음)만 앱 안의 것을 쓴다. 그 뒤 다른 것을 복사했다면 붙이지 않는다
        match &self.clip {
            Some(c) if mine || c.seq.is_none() => {
                let pages = c.pages.clone();
                self.insert_copies(id, before, pages)
            }
            _ => Err(Error::new("CLIPBOARD_EMPTY", "붙여 넣을 쪽이 없습니다. 먼저 쪽을 복사(Ctrl+C)하세요")),
        }
    }

    pub fn paste_pdf(&mut self, id: u32, before: Option<u64>, bytes: Vec<u8>) -> Result<(DocState, Vec<u64>)> {
        let source = self.add_source("붙여넣은 쪽.pdf", None, bytes, None)?;
        let pages = self.make_pages(source);
        let ids: Vec<u64> = pages.iter().map(|p| p.id).collect();
        self.insert_pages(id, before, pages)?;
        Ok((self.state(id)?, ids))
    }
}

#[cfg(windows)]
mod os {
    use windows::core::w;
    use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
    use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber, OpenClipboard, RegisterClipboardFormatW, SetClipboardData};
    use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE};

    fn format() -> u32 {
        unsafe { RegisterClipboardFormatW(w!("ModuPDF.Pages.v1")) }
    }

    struct Open;
    impl Open {
        fn new(owner: isize) -> Option<Open> {
            for _ in 0..10 {
                if unsafe { OpenClipboard(Some(HWND(owner as *mut _))) }.is_ok() {
                    return Some(Open);
                }
                std::thread::sleep(std::time::Duration::from_millis(30));
            }
            None
        }
    }
    impl Drop for Open {
        fn drop(&mut self) {
            let _ = unsafe { CloseClipboard() };
        }
    }

    pub fn seq() -> Option<u32> {
        Some(unsafe { GetClipboardSequenceNumber() })
    }

    /// 앞 8바이트는 길이(GlobalSize는 실제보다 크게 나올 수 있다)
    pub fn write(owner: isize, data: &[u8]) -> Option<u32> {
        let f = format();
        if f == 0 {
            return None;
        }
        {
            let _open = Open::new(owner)?;
            unsafe {
                EmptyClipboard().ok()?;
                let h: HGLOBAL = GlobalAlloc(GMEM_MOVEABLE, data.len() + 8).ok()?;
                let p = GlobalLock(h) as *mut u8;
                if p.is_null() {
                    let _ = GlobalFree(Some(h));
                    return None;
                }
                std::ptr::copy_nonoverlapping((data.len() as u64).to_le_bytes().as_ptr(), p, 8);
                std::ptr::copy_nonoverlapping(data.as_ptr(), p.add(8), data.len());
                let _ = GlobalUnlock(h);
                // 성공하면 메모리는 Windows 소유가 된다
                if SetClipboardData(f, Some(HANDLE(h.0))).is_err() {
                    let _ = GlobalFree(Some(h));
                    return None;
                }
            }
        }
        seq()
    }

    pub fn read(owner: isize) -> Option<Vec<u8>> {
        let f = format();
        let _open = Open::new(owner)?;
        unsafe {
            let h = HGLOBAL(GetClipboardData(f).ok()?.0);
            let size = GlobalSize(h);
            let p = GlobalLock(h) as *const u8;
            if p.is_null() || size < 8 {
                return None;
            }
            let mut len = [0u8; 8];
            std::ptr::copy_nonoverlapping(p, len.as_mut_ptr(), 8);
            let len = u64::from_le_bytes(len) as usize;
            let out = (len <= size - 8).then(|| std::slice::from_raw_parts(p.add(8), len).to_vec());
            let _ = GlobalUnlock(h);
            out
        }
    }
}

#[cfg(not(windows))]
mod os {
    pub fn seq() -> Option<u32> {
        None
    }
    pub fn write(_: isize, _: &[u8]) -> Option<u32> {
        None
    }
    pub fn read(_: isize) -> Option<Vec<u8>> {
        None
    }
}
