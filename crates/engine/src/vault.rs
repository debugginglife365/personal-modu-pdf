//! 서명·도장 보관함. 이 PC의 이 Windows 계정에서만 풀리도록 DPAPI로 암호화해 저장한다.
//! - 위치: %LOCALAPPDATA%\ModuPDF\vault (로밍 폴더 %APPDATA% 사용 금지)
//! - 내보내기·동기화 기능 없음, 로그·임시 파일에 이미지·이름을 남기지 않음(임시 파일은 암호문만)
//! - Windows가 아니면 DPAPI가 없으므로 기본 보관함은 꺼진다(시험에서는 `SecretStore`를 주입).
use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub trait SecretStore: Send + Sync {
    fn protect(&self, plain: &[u8]) -> Result<Vec<u8>>;
    fn unprotect(&self, enc: &[u8]) -> Result<Vec<u8>>;
    /// 실제로 계정 단위 보호를 하는 구현인가
    fn is_real(&self) -> bool;
}

/// Windows DPAPI(CryptProtectData, 현재 사용자 범위). 다른 계정·다른 PC로 파일을 복사하면 풀 수 없다.
#[cfg(windows)]
pub struct Dpapi;

#[cfg(windows)]
const ENTROPY: &[u8] = b"ModuPDF.vault.v1";

#[cfg(windows)]
impl SecretStore for Dpapi {
    fn protect(&self, plain: &[u8]) -> Result<Vec<u8>> {
        use windows::core::PCWSTR;
        use windows::Win32::Foundation::{LocalFree, HLOCAL};
        use windows::Win32::Security::Cryptography::{CryptProtectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB};
        unsafe {
            let input = CRYPT_INTEGER_BLOB { cbData: plain.len() as u32, pbData: plain.as_ptr() as *mut u8 };
            let entropy = CRYPT_INTEGER_BLOB { cbData: ENTROPY.len() as u32, pbData: ENTROPY.as_ptr() as *mut u8 };
            let mut out = CRYPT_INTEGER_BLOB::default();
            CryptProtectData(&input, PCWSTR::null(), Some(&entropy), None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out).map_err(|e| Error::new("IO", format!("서명 보관함 암호화에 실패했습니다 ({e})")))?;
            let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
            let _ = LocalFree(Some(HLOCAL(out.pbData as *mut _)));
            Ok(v)
        }
    }
    fn unprotect(&self, enc: &[u8]) -> Result<Vec<u8>> {
        use windows::Win32::Foundation::{LocalFree, HLOCAL};
        use windows::Win32::Security::Cryptography::{CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB};
        unsafe {
            let input = CRYPT_INTEGER_BLOB { cbData: enc.len() as u32, pbData: enc.as_ptr() as *mut u8 };
            let entropy = CRYPT_INTEGER_BLOB { cbData: ENTROPY.len() as u32, pbData: ENTROPY.as_ptr() as *mut u8 };
            let mut out = CRYPT_INTEGER_BLOB::default();
            CryptUnprotectData(&input, None, Some(&entropy), None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out).map_err(|e| Error::new("IO", format!("서명 보관함을 풀지 못했습니다. 다른 계정·PC에서 만든 항목일 수 있습니다 ({e})")))?;
            let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
            let _ = LocalFree(Some(HLOCAL(out.pbData as *mut _)));
            Ok(v)
        }
    }
    fn is_real(&self) -> bool {
        true
    }
}

/// DPAPI가 없는 환경에서 보관함을 쓰지 못하게 하는 구현
pub struct Unavailable;
impl SecretStore for Unavailable {
    fn protect(&self, _: &[u8]) -> Result<Vec<u8>> {
        Err(Error::new("IO", "이 환경에서는 서명 보관함을 쓸 수 없습니다(Windows 전용)"))
    }
    fn unprotect(&self, _: &[u8]) -> Result<Vec<u8>> {
        Err(Error::new("IO", "이 환경에서는 서명 보관함을 쓸 수 없습니다(Windows 전용)"))
    }
    fn is_real(&self) -> bool {
        false
    }
}

/// 시험 전용 대체 구현(보안 없음). 앱 코드에서 쓰지 않는다.
#[doc(hidden)]
pub struct TestStore(pub u8);
impl SecretStore for TestStore {
    fn protect(&self, plain: &[u8]) -> Result<Vec<u8>> {
        Ok(plain.iter().enumerate().map(|(i, b)| b ^ self.0 ^ (i as u8)).collect())
    }
    fn unprotect(&self, enc: &[u8]) -> Result<Vec<u8>> {
        self.protect(enc)
    }
    fn is_real(&self) -> bool {
        false
    }
}

pub fn default_store() -> Arc<dyn SecretStore> {
    #[cfg(windows)]
    {
        Arc::new(Dpapi)
    }
    #[cfg(target_os = "macos")]
    {
        Arc::new(crate::macos::Keychain)
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        Arc::new(Unavailable)
    }
}

/// 보관함 기본 폴더. Windows는 %LOCALAPPDATA%\ModuPDF\vault. %APPDATA%(로밍)는 절대 쓰지 않는다.
pub fn default_dir() -> Option<PathBuf> {
    if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(|p| PathBuf::from(p).join("ModuPDF").join("vault"))
    } else {
        if cfg!(target_os = "macos") {
            return std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support/ModuPDF/vault"));
        }
        let base = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))?;
        Some(base.join("ModuPDF").join("vault"))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultItem {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub created_at: u64,
    pub w_px: u32,
    pub h_px: u32,
}

#[derive(Serialize, Deserialize)]
struct Record {
    #[serde(flatten)]
    meta: VaultItem,
    png_b64: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VaultStatus {
    pub protected: bool,
    pub dir: String,
    pub count: usize,
}

pub struct Vault {
    dir: PathBuf,
    store: Arc<dyn SecretStore>,
}

fn valid_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

fn new_id() -> Result<String> {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).map_err(|e| Error::internal(format!("난수 생성 실패: {e}")))?;
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

impl Vault {
    pub fn new(dir: PathBuf, store: Arc<dyn SecretStore>) -> Self {
        Vault { dir, store }
    }

    pub fn is_protected(&self) -> bool {
        self.store.is_real()
    }

    fn path(&self, id: &str) -> Result<PathBuf> {
        if !valid_id(id) {
            return Err(Error::invalid("올바르지 않은 보관함 항목입니다"));
        }
        Ok(self.dir.join(format!("{id}.sig")))
    }

    fn ids(&self) -> Vec<String> {
        let Ok(rd) = std::fs::read_dir(&self.dir) else { return vec![] };
        let mut v: Vec<String> = rd.flatten().filter_map(|e| e.file_name().to_str().and_then(|n| n.strip_suffix(".sig").map(|s| s.to_string()))).filter(|s| valid_id(s)).collect();
        v.sort();
        v
    }

    fn read(&self, id: &str) -> Result<Record> {
        let enc = std::fs::read(self.path(id)?).map_err(|_| Error::invalid("보관함에 없는 항목입니다"))?;
        let plain = self.store.unprotect(&enc)?;
        serde_json::from_slice(&plain).map_err(|_| Error::new("IO", "보관함 항목이 손상되었습니다"))
    }

    fn write(&self, rec: &Record) -> Result<()> {
        std::fs::create_dir_all(&self.dir)?;
        let plain = serde_json::to_vec(rec).map_err(|e| Error::internal(e.to_string()))?;
        let enc = self.store.protect(&plain)?;
        let p = self.path(&rec.meta.id)?;
        let tmp = p.with_extension("sig-part"); // 암호문만 담는 임시 파일
        std::fs::write(&tmp, enc)?;
        std::fs::rename(&tmp, &p).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            Error::io(e)
        })
    }

    pub fn status(&self) -> VaultStatus {
        VaultStatus { protected: self.store.is_real(), dir: self.dir.display().to_string(), count: self.ids().len() }
    }

    pub fn list(&self) -> Vec<VaultItem> {
        let mut v: Vec<VaultItem> = self.ids().iter().filter_map(|id| self.read(id).ok().map(|r| r.meta)).collect();
        v.sort_by_key(|i| i.created_at);
        v
    }

    /// 이미지 바이트(PNG/JPEG 등)를 PNG(RGBA, 최대 1600px)로 정리해 암호화 저장
    pub fn add(&self, name: &str, kind: &str, image_bytes: &[u8]) -> Result<VaultItem> {
        if kind != "signature" && kind != "stamp" {
            return Err(Error::invalid("종류는 signature 또는 stamp여야 합니다"));
        }
        if image_bytes.len() > 20 * 1024 * 1024 {
            return Err(Error::invalid("이미지가 너무 큽니다"));
        }
        let mut img = image::load_from_memory(image_bytes)?;
        if img.width().max(img.height()) > 1600 {
            img = img.resize(1600, 1600, image::imageops::FilterType::Lanczos3);
        }
        let rgba = img.to_rgba8();
        let (w, h) = rgba.dimensions();
        let mut png = vec![];
        image::DynamicImage::ImageRgba8(rgba).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)?;
        let meta = VaultItem { id: new_id()?, name: name.trim().chars().take(60).collect(), kind: kind.into(), created_at: now_ms(), w_px: w, h_px: h };
        use base64::Engine as _;
        self.write(&Record { meta: meta.clone(), png_b64: base64::engine::general_purpose::STANDARD.encode(&png) })?;
        Ok(meta)
    }

    pub fn rename(&self, id: &str, name: &str) -> Result<VaultItem> {
        let mut r = self.read(id)?;
        r.meta.name = name.trim().chars().take(60).collect();
        self.write(&r)?;
        Ok(r.meta)
    }

    /// 복호화한 PNG. 메모리에서만 다루고 디스크에 쓰지 않는다.
    pub fn png(&self, id: &str) -> Result<Vec<u8>> {
        use base64::Engine as _;
        let r = self.read(id)?;
        base64::engine::general_purpose::STANDARD.decode(r.png_b64).map_err(|_| Error::new("IO", "보관함 항목이 손상되었습니다"))
    }

    pub fn delete(&self, id: &str) -> Result<()> {
        let p = self.path(id)?;
        // 내용을 0으로 덮은 뒤 지운다(복구 도구 방지용 최선의 노력)
        if let Ok(meta) = std::fs::metadata(&p) {
            let _ = std::fs::write(&p, vec![0u8; meta.len() as usize]);
        }
        std::fs::remove_file(&p).map_err(|_| Error::invalid("보관함에 없는 항목입니다"))
    }

    pub fn clear(&self) -> Result<usize> {
        let ids = self.ids();
        let n = ids.len();
        for id in ids {
            self.delete(&id)?;
        }
        // 남은 임시 조각도 정리
        if let Ok(rd) = std::fs::read_dir(&self.dir) {
            for e in rd.flatten() {
                if e.file_name().to_string_lossy().ends_with(".sig-part") {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
        Ok(n)
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }
}
