mod common;
use common::*;
use modupdf_engine::table::{as_number, write_xlsx};
use modupdf_engine::testutil::*;
use modupdf_engine::types::*;
use modupdf_engine::*;

/// 3열 3행 테두리 표. 첫 행은 2·3열이 병합돼 있다.
fn ruled_pdf() -> Vec<u8> {
    let mut c = String::from("1 w ");
    for y in [700, 670, 640, 610] {
        c += &format!("50 {y} m 350 {y} l S ");
    }
    c += "50 610 m 50 700 l S 150 610 m 150 700 l S 350 610 m 350 700 l S 250 610 m 250 670 l S ";
    for (x, y, t) in [(60, 680, "Item"), (200, 680, "Amount"), (60, 650, "Apple"), (160, 650, "1,200"), (260, 650, "12.5%"), (60, 620, "Phone"), (160, 620, "010123"), (260, 620, "7")] {
        c += &format!("BT /F1 12 Tf {x} {y} Td ({t}) Tj ET ");
    }
    raw_pdf(
        &[
            "<< /Type /Catalog /Pages 2 0 R >>".into(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 800] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".into(),
            format!("<< /Length {} >>\nstream\n{c}\nendstream", c.len()),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
        ],
        "",
    )
}

#[test]
fn ruled_table_with_merged_cell_to_xlsx() {
    let mut s = Session::new();
    let d = open(&mut s, "t.pdf", ruled_pdf());
    let t = s.extract_tables(d.id, &[d.pages[0].id], Rect::new(0.1, 0.11, 0.8, 0.14), None).unwrap().remove(0);
    let got: Vec<(usize, usize, usize, usize, &str)> = t.cells.iter().map(|c| (c.r, c.c, c.rs, c.cs, c.text.as_str())).collect();
    assert!(t.ruled);
    assert_eq!(got, vec![(0, 0, 1, 1, "Item"), (0, 1, 1, 2, "Amount"), (1, 0, 1, 1, "Apple"), (1, 1, 1, 1, "1,200"), (1, 2, 1, 1, "12.5%"), (2, 0, 1, 1, "Phone"), (2, 1, 1, 1, "010123"), (2, 2, 1, 1, "7")]);
    let dir = tmpdir();
    let out = dir.path().join("t.xlsx");
    write_xlsx(&[t], &out).unwrap();
    assert!(std::fs::metadata(out).unwrap().len() > 3000);
}

#[test]
fn borderless_table_uses_gaps_and_manual_columns() {
    let mut s = Session::new();
    let d = open(&mut s, "b.pdf", text_pdf(&[vec!["이름          수량", "사과          10", "배            7"]]));
    let id = d.pages[0].id;
    let region = Rect::new(0.0, 0.0, 1.0, 0.5);
    let t = s.extract_tables(d.id, &[id], region, None).unwrap().remove(0);
    assert!(!t.ruled);
    assert_eq!((t.cols.len() - 1, t.n_rows), (2, 3), "{t:?}");
    let one = s.extract_tables(d.id, &[id], region, Some(&[])).unwrap().remove(0);
    assert_eq!(one.cols.len(), 2);
}

#[test]
fn numbers_keep_identifiers_as_text() {
    assert_eq!(as_number("1,200"), Some((1200.0, "#,##0".into())));
    assert_eq!(as_number("-3.50"), Some((-3.5, "0.00".into())));
    assert_eq!(as_number("12.5%").map(|x| x.1), Some("0.0%".into()));
    for t in ["010123", "900101-1234567", "1,23", "1234567890123456", "2026.12.22", "", "abc"] {
        assert_eq!(as_number(t), None, "{t}");
    }
}
