mod common;
use common::*;
use modupdf_engine::vault::*;
use modupdf_engine::*;
use std::sync::Arc;

fn png(w: u32, h: u32) -> Vec<u8> {
    let im = image::RgbaImage::from_fn(w, h, |x, y| image::Rgba([(x % 255) as u8, (y % 255) as u8, 50, 255]));
    let mut v = vec![];
    image::DynamicImage::ImageRgba8(im).write_to(&mut std::io::Cursor::new(&mut v), image::ImageFormat::Png).unwrap();
    v
}

#[test]
fn vault_roundtrip_is_encrypted_on_disk() {
    let dir = tmpdir();
    let v = Vault::new(dir.path().join("vault"), Arc::new(TestStore(0x5A)));
    let it = v.add("내 서명 홍길동", "signature", &png(300, 120)).unwrap();
    assert_eq!((it.w_px, it.h_px), (300, 120));
    assert_eq!(v.list().len(), 1);
    assert_eq!(v.list()[0].name, "내 서명 홍길동");
    let back = v.png(&it.id).unwrap();
    assert!(back.starts_with(b"\x89PNG"));
    // 디스크에는 평문 PNG·이름이 없다
    let f = dir.path().join("vault").join(format!("{}.sig", it.id));
    let raw = std::fs::read(&f).unwrap();
    assert!(!raw.windows(4).any(|w| w == b"\x89PNG") && !raw.windows(3).any(|w| w == b"PNG"));
    assert!(!String::from_utf8_lossy(&raw).contains("홍길동") && !raw.windows("홍길동".len()).any(|w| w == "홍길동".as_bytes()));
    // 폴더에는 .sig만 있고 임시 조각이 남지 않는다
    let names: Vec<String> = std::fs::read_dir(dir.path().join("vault")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().to_string()).collect();
    assert_eq!(names.len(), 1);
    assert!(names[0].ends_with(".sig"));
    // 다른 키(= 다른 계정·PC)에서는 열리지 않는다
    let other = Vault::new(dir.path().join("vault"), Arc::new(TestStore(0x11)));
    assert!(other.list().is_empty());
    assert!(other.png(&it.id).is_err());
}

#[test]
fn vault_delete_clear_rename_and_validation() {
    let dir = tmpdir();
    let v = Vault::new(dir.path().join("v"), Arc::new(TestStore(7)));
    let a = v.add("a", "stamp", &png(50, 50)).unwrap();
    let b = v.add("b", "signature", &png(2400, 1200)).unwrap();
    assert_eq!(b.w_px, 1600, "큰 이미지는 1600px로 줄임");
    assert_eq!(v.rename(&a.id, "도장").unwrap().name, "도장");
    assert_eq!(v.list().iter().find(|i| i.id == a.id).unwrap().name, "도장");
    // 경로 탈출·이상한 id 거부
    for bad in ["../x", "..\\x", "a/b", "", "zz", &"G".repeat(32)] {
        assert!(v.png(bad).is_err(), "{bad}");
        assert!(v.delete(bad).is_err(), "{bad}");
    }
    assert!(v.add("x", "other", &png(5, 5)).is_err());
    assert!(v.add("x", "stamp", b"not an image").is_err());
    v.delete(&a.id).unwrap();
    assert_eq!(v.list().len(), 1);
    assert!(v.delete(&a.id).is_err());
    assert_eq!(v.clear().unwrap(), 1);
    assert!(v.list().is_empty());
    assert_eq!(v.status().count, 0);
    assert!(!v.status().protected, "시험용 저장소는 보호 아님으로 표시");
}

#[test]
fn vault_unavailable_without_dpapi() {
    let dir = tmpdir();
    let v = Vault::new(dir.path().join("v"), Arc::new(Unavailable));
    assert!(v.add("a", "stamp", &png(10, 10)).is_err());
    assert!(!v.status().protected);
}

#[test]
fn vault_image_goes_to_session_memory_only() {
    // 보관함 이미지를 세션에 올려도(vault_use) 디스크에 풀린 파일이 생기지 않는다
    let dir = tmpdir();
    let v = Vault::new(dir.path().join("v"), Arc::new(TestStore(9)));
    let it = v.add("s", "signature", &png(40, 20)).unwrap();
    let mut s = Session::new();
    let info = s.image_register(&v.png(&it.id).unwrap()).unwrap();
    assert_eq!((info.w_px, info.h_px), (40, 20));
    let files: Vec<_> = std::fs::read_dir(dir.path()).unwrap().collect();
    assert_eq!(files.len(), 1, "보관함 폴더 외에 파일이 생기면 안 됨");
}

#[test]
fn default_dir_never_roaming() {
    // 소스에서 로밍 폴더(APPDATA)를 쓰지 않는다는 규칙을 코드로 고정
    let src = include_str!("../src/vault.rs");
    assert!(src.contains("LOCALAPPDATA"));
    assert!(!src.contains("var_os(\"APPDATA\")") && !src.contains("var(\"APPDATA\")"));
}

#[test]
fn settings_roundtrip_and_sanitize() {
    use modupdf_engine::settings::*;
    let dir = tmpdir();
    let p = dir.path().join("s").join("settings.json");
    assert_eq!(load(&p), Settings::default());
    let mut s = Settings::default();
    s.theme = "weird".into();
    s.default_dpi = 5000;
    s.recent_files = (0..20).map(|i| format!("a{i}.pdf")).collect();
    let saved = save(&p, &s).unwrap();
    assert_eq!((saved.theme.as_str(), saved.default_dpi, saved.recent_files.len()), ("system", 600, 10));
    assert_eq!(load(&p), saved);
    // 깨진 파일은 기본값
    std::fs::write(&p, b"{not json").unwrap();
    assert_eq!(load(&p), Settings::default());
    // API 키 같은 필드는 구조에 없다
    let js = serde_json::to_string(&Settings::default()).unwrap();
    assert!(!js.to_lowercase().contains("apikey") && !js.to_lowercase().contains("password"));
}
