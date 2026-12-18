//! 이미지 쪽만으로 된 PDF를 직접 쓴다(안전 마스킹 저장·이미지→PDF·검색 가능한 PDF).
//! 원본 글자·주석·첨부·북마크·메타데이터(Info/XMP)를 한 바이트도 싣지 않는다.
use crate::types::Rect;
use std::collections::BTreeMap;
use std::fmt::Write as _;

pub struct TextWord {
    pub text: String,
    /// 정규화(0~1, 쪽 왼쪽 위 원점)
    pub rect: Rect,
}

pub struct ImgPage {
    pub jpeg: Vec<u8>,
    pub w_px: u32,
    pub h_px: u32,
    pub gray: bool,
    pub w_pt: f32,
    pub h_pt: f32,
    pub words: Vec<TextWord>,
    /// 이미지를 놓을 위치(x, y, w, h; pt, 왼쪽 아래 원점). None이면 쪽 전체.
    pub place: Option<(f32, f32, f32, f32)>,
}

struct W {
    buf: Vec<u8>,
    offs: Vec<usize>,
}
impl W {
    fn reserve(&mut self) -> usize {
        self.offs.push(usize::MAX);
        self.offs.len()
    }
    fn fill(&mut self, n: usize, body: &[u8]) {
        self.offs[n - 1] = self.buf.len();
        self.buf.extend_from_slice(format!("{n} 0 obj\n").as_bytes());
        self.buf.extend_from_slice(body);
        self.buf.extend_from_slice(b"\nendobj\n");
    }
    fn stream(dict: &str, data: &[u8]) -> Vec<u8> {
        let mut v = format!("<< {dict} /Length {} >>\nstream\n", data.len()).into_bytes();
        v.extend_from_slice(data);
        v.extend_from_slice(b"\nendstream");
        v
    }
}

fn f(x: f32) -> String {
    let s = format!("{:.3}", x);
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// 이미지 없이 보이지 않는 글자 층만 있는 PDF(qpdf로 원본 위에 겹치기용). 각 항목은 (쪽 너비 pt, 높이 pt, 단어들).
pub fn write_text_layer_pdf(pages: &[(f32, f32, Vec<TextWord>)]) -> Vec<u8> {
    let v: Vec<ImgPage> = pages
        .iter()
        .map(|(w, h, words)| ImgPage { jpeg: vec![], w_px: 0, h_px: 0, gray: false, w_pt: *w, h_pt: *h, words: words.iter().map(|t| TextWord { text: t.text.clone(), rect: t.rect }).collect(), place: None })
        .collect();
    write_image_pdf(&v)
}

pub fn write_image_pdf(pages: &[ImgPage]) -> Vec<u8> {
    let mut w = W { buf: b"%PDF-1.5\n%\xE2\xE3\xCF\xD3\n".to_vec(), offs: vec![] };
    let catalog = w.reserve();
    let pages_obj = w.reserve();
    // 글자층 글꼴(필요할 때만)
    let any_text = pages.iter().any(|p| !p.words.is_empty());
    let mut cids: BTreeMap<char, u16> = BTreeMap::new();
    if any_text {
        for p in pages {
            for wd in &p.words {
                for c in wd.text.chars() {
                    let n = cids.len() as u16 + 1;
                    cids.entry(c).or_insert(n);
                }
            }
        }
    }
    let (font_obj, tounicode_obj, desc_obj, fd_obj) = (w.reserve(), w.reserve(), w.reserve(), w.reserve());
    let mut kids = vec![];
    for p in pages {
        let page = w.reserve();
        let content = w.reserve();
        let img = w.reserve();
        let has_img = !p.jpeg.is_empty();
        kids.push(page);
        let cs = if p.gray { "/DeviceGray" } else { "/DeviceRGB" };
        let imgdict = format!("/Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace {} /BitsPerComponent 8 /Filter /DCTDecode", p.w_px, p.h_px, cs);
        if has_img {
            w.fill(img, &W::stream(&imgdict, &p.jpeg));
        } else {
            w.fill(img, b"null");
        }
        let mut c = String::new();
        let (px, py, pw, ph) = p.place.unwrap_or((0.0, 0.0, p.w_pt, p.h_pt));
        if has_img {
            let _ = write!(c, "q {} 0 0 {} {} {} cm /Im0 Do Q\n", f(pw), f(ph), f(px), f(py));
        }
        if !p.words.is_empty() {
            c.push_str("BT 3 Tr\n");
            for wd in &p.words {
                let n = wd.text.chars().count().max(1) as f32;
                let box_w = (wd.rect.w * p.w_pt).max(1.0);
                let size = (wd.rect.h * p.h_pt).clamp(1.0, 200.0);
                let tz = (box_w / (n * size) * 100.0).clamp(1.0, 2000.0);
                let x = wd.rect.x * p.w_pt;
                let y = p.h_pt - (wd.rect.y + wd.rect.h) * p.h_pt + size * 0.2;
                let _ = write!(c, "/F1 {} Tf {} Tz 1 0 0 1 {} {} Tm <", f(size), f(tz), f(x), f(y));
                for ch in wd.text.chars() {
                    let _ = write!(c, "{:04X}", cids[&ch]);
                }
                c.push_str("> Tj\n");
            }
            c.push_str("ET\n");
        }
        w.fill(content, &W::stream("", c.as_bytes()));
        let xo = if has_img { format!("/XObject << /Im0 {img} 0 R >> ") } else { String::new() };
        let fo = if any_text { format!("/Font << /F1 {font_obj} 0 R >> ") } else { String::new() };
        let res = format!("/Resources << {xo}{fo}>>");
        w.fill(page, format!("<< /Type /Page /Parent {pages_obj} 0 R /MediaBox [0 0 {} {}] {res} /Contents {content} 0 R >>", f(p.w_pt), f(p.h_pt)).as_bytes());
    }
    let kids_s: String = kids.iter().map(|k| format!("{k} 0 R")).collect::<Vec<_>>().join(" ");
    w.fill(pages_obj, format!("<< /Type /Pages /Kids [{kids_s}] /Count {} >>", kids.len()).as_bytes());
    w.fill(catalog, format!("<< /Type /Catalog /Pages {pages_obj} 0 R >>").as_bytes());
    // 글꼴 객체(글자가 없으면 빈 자리만 채움)
    if any_text {
        w.fill(font_obj, format!("<< /Type /Font /Subtype /Type0 /BaseFont /ModuPDF-Invisible /Encoding /Identity-H /DescendantFonts [{desc_obj} 0 R] /ToUnicode {tounicode_obj} 0 R >>").as_bytes());
        w.fill(desc_obj, format!("<< /Type /Font /Subtype /CIDFontType2 /BaseFont /ModuPDF-Invisible /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor {fd_obj} 0 R /DW 1000 /CIDToGIDMap /Identity >>").as_bytes());
        w.fill(fd_obj, b"<< /Type /FontDescriptor /FontName /ModuPDF-Invisible /Flags 4 /FontBBox [0 -200 1000 800] /ItalicAngle 0 /Ascent 800 /Descent -200 /CapHeight 700 /StemV 80 >>");
        let mut cm = String::from("/CIDInit /ProcSet findresource begin 12 dict begin begincmap /CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def /CMapName /Adobe-Identity-UCS def /CMapType 2 def 1 begincodespacerange <0000> <FFFF> endcodespacerange\n");
        let items: Vec<(&char, &u16)> = cids.iter().collect();
        for chunk in items.chunks(100) {
            let _ = writeln!(cm, "{} beginbfchar", chunk.len());
            for (ch, cid) in chunk {
                let mut buf = [0u16; 2];
                let enc = ch.encode_utf16(&mut buf);
                let hex: String = enc.iter().map(|u| format!("{:04X}", u)).collect();
                let _ = writeln!(cm, "<{:04X}> <{}>", cid, hex);
            }
            cm.push_str("endbfchar\n");
        }
        cm.push_str("endcmap CMapName currentdict /CMap defineresource pop end end");
        w.fill(tounicode_obj, &W::stream("", cm.as_bytes()));
    } else {
        for o in [font_obj, tounicode_obj, desc_obj, fd_obj] {
            w.fill(o, b"null");
        }
    }
    let xref_at = w.buf.len();
    let n = w.offs.len() + 1;
    let mut x = format!("xref\n0 {n}\n0000000000 65535 f \n");
    for o in &w.offs {
        let _ = write!(x, "{:010} 00000 n \n", o);
    }
    w.buf.extend_from_slice(x.as_bytes());
    w.buf.extend_from_slice(format!("trailer\n<< /Size {n} /Root {catalog} 0 R >>\nstartxref\n{xref_at}\n%%EOF\n").as_bytes());
    w.buf
}
