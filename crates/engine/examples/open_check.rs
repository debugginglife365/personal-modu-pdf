//! 폴더의 PDF가 열리는지만 확인한다(내용은 출력하지 않음): open_check <dir>
use std::path::PathBuf;
fn walk(d: &std::path::Path, out: &mut Vec<PathBuf>) {
    if let Ok(rd) = std::fs::read_dir(d) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() { if !p.ends_with("node_modules") && !p.ends_with(".venv") { walk(&p, out) } }
            else if p.extension().map(|x| x.eq_ignore_ascii_case("pdf")).unwrap_or(false) { out.push(p) }
        }
    }
}
fn main() {
    let dir = PathBuf::from(std::env::args().nth(1).expect("dir"));
    let mut v = vec![]; walk(&dir, &mut v); v.sort();
    let (mut ok, mut bad) = (0, 0);
    for (i, p) in v.iter().enumerate() {
        let mut s = modupdf_engine::Session::new();
        match s.open_path(p, None) {
            Ok(r) => { ok += 1; println!("{i}\tOK\t{}", r.0.pages.len()) }
            Err(e) => { bad += 1; println!("{i}\tFAIL\t{}", e.code) }
        }
    }
    println!("TOTAL {} ok {ok} fail {bad}", v.len());
}
