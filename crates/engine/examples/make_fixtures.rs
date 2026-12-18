//! 화면 시험용 합성 PDF를 만든다(가짜 개인정보만 사용): make_fixtures <출력 폴더>
use modupdf_engine::testutil::*;
fn main() {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).expect("출력 폴더"));
    std::fs::create_dir_all(&dir).unwrap();
    let pages: Vec<Vec<&str>> = vec![
        vec!["계약서", "", "성명: 홍길동", "주민등록번호: 900101-1234567", "전화번호: 010-1234-5678", "이메일: gildong@example.com", "계좌: 110-123-456789"],
        vec!["제2쪽", "", "담당자 연락처: 010-9999-0000", "본 계약은 양 당사자의 합의로 성립한다."],
        vec!["제3쪽", "", "서명란"],
    ];
    let text = text_pdf(&pages);
    write_tmp(&dir, "korean.pdf", &text);
    write_tmp(&dir, "scan.pdf", &scan_pdf(&pages));
    write_tmp(&dir, "rotated.pdf", &rotated_pdf(&pages, &[0, 90, 270]));
    match encrypted_pdf(&text, "1234") {
        Some(b) => { write_tmp(&dir, "encrypted.pdf", &b); }
        None => eprintln!("qpdf가 없어 encrypted.pdf를 만들지 못했습니다"),
    }
    let many: Vec<Vec<String>> = (1..=150).map(|i| vec![format!("{i}쪽"), "긴 문서 시험".to_string()]).collect();
    let refs: Vec<Vec<&str>> = many.iter().map(|v| v.iter().map(|s| s.as_str()).collect()).collect();
    write_tmp(&dir, "big150.pdf", &text_pdf(&refs));
    println!("done {}", dir.display());
}
