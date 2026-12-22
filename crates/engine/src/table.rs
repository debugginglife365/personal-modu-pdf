//! 영역 안의 표 추출(선 우선, 없으면 글자 간격)과 xlsx 저장.
//! 좌표는 "화면 좌표": 고유 회전과 사용자 회전이 반영되고 자르기는 반영하지 않은 쪽의 0~1.
use crate::error::{Error, Result};
use crate::session::Session;
use crate::text::{geom_of, norm};
use crate::types::*;
use pdfium_render::prelude::*;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// 가로선은 (y, x0, x1), 세로선은 (x, y0, y1)
#[derive(Clone, Copy, Debug)]
pub struct Seg {
    pub at: f32,
    pub from: f32,
    pub to: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Cell {
    pub r: usize,
    pub c: usize,
    pub rs: usize,
    pub cs: usize,
    pub text: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Table {
    /// 열 경계(화면 좌표 x). 열 수 = 길이 - 1
    pub cols: Vec<f32>,
    pub n_rows: usize,
    pub cells: Vec<Cell>,
    /// 테두리 선으로 열을 나눴는지
    pub ruled: bool,
}

const TOL: f32 = 0.006;

/// 가까운 값끼리 묶어 평균을 돌려준다
fn cluster(mut v: Vec<f32>) -> Vec<f32> {
    v.sort_by(f32::total_cmp);
    let mut out: Vec<(f32, f32, usize)> = vec![]; // (합, 마지막 값, 개수)
    for x in v {
        match out.last_mut() {
            Some(g) if x - g.1 <= TOL => *g = (g.0 + x, x, g.2 + 1),
            _ => out.push((x, x, 1)),
        }
    }
    out.into_iter().map(|g| g.0 / g.2 as f32).collect()
}

/// 선이 여러 조각이어도 합쳐서 [a,b] 구간의 절반 넘게 덮는지
fn covered(segs: &[Seg], at: f32, a: f32, b: f32) -> bool {
    let len: f32 = segs.iter().filter(|s| (s.at - at).abs() <= TOL).map(|s| (s.to.min(b) - s.from.max(a)).max(0.0)).sum();
    len > (b - a) * 0.5
}

/// 같은 줄의 글자 묶음
fn lines_of<'a>(words: &[&'a Word]) -> Vec<Vec<&'a Word>> {
    let mut w = words.to_vec();
    w.sort_by(|a, b| a.rect.center().1.total_cmp(&b.rect.center().1));
    let mut out: Vec<Vec<&Word>> = vec![];
    for x in w {
        match out.last_mut() {
            Some(l) if (x.rect.center().1 - l[0].rect.center().1).abs() < l[0].rect.h.min(x.rect.h) * 0.6 => l.push(x),
            _ => out.push(vec![x]),
        }
    }
    for l in &mut out {
        l.sort_by(|a, b| a.rect.x.total_cmp(&b.rect.x));
    }
    out
}

/// 테두리가 없을 때: 거의 모든 줄에서 비어 있는 세로 틈을 열 경계로 본다
fn gap_cols(lines: &[Vec<&Word>], region: &Rect) -> Vec<f32> {
    let mut h: Vec<f32> = lines.iter().flatten().map(|w| w.rect.h).collect();
    h.sort_by(f32::total_cmp);
    let min_gap = h.get(h.len() / 2).copied().unwrap_or(0.01) * 0.6;
    let allow = lines.len() / 8; // 제목처럼 틈을 가로지르는 줄은 조금 허용
    const N: usize = 1000;
    let mut used = vec![0usize; N];
    for l in lines {
        let mut hit = vec![false; N];
        for w in l {
            let a = (((w.rect.x - region.x) / region.w) * N as f32).max(0.0) as usize;
            let b = ((((w.rect.right() - region.x) / region.w) * N as f32).ceil() as usize).min(N);
            for c in hit.iter_mut().take(b).skip(a.min(N)) {
                *c = true;
            }
        }
        for (u, c) in used.iter_mut().zip(hit) {
            *u += c as usize;
        }
    }
    let mut cols = vec![region.x];
    let (mut start, mut seen) = (None, false);
    for (i, u) in used.iter().enumerate() {
        if *u <= allow {
            start.get_or_insert(i);
        } else {
            if let Some(s) = start.take() {
                if seen && (i - s) as f32 / N as f32 * region.w >= min_gap {
                    cols.push(region.x + (s + i) as f32 / 2.0 / N as f32 * region.w);
                }
            }
            seen = true;
        }
    }
    cols.push(region.right());
    cols
}

/// 단어와 선에서 표를 만든다. `manual`은 사용자가 정한 안쪽 열 경계.
pub fn build(words: &[Word], hor: &[Seg], ver: &[Seg], region: &Rect, manual: Option<&[f32]>) -> Table {
    let inside: Vec<&Word> = words.iter().filter(|w| { let (x, y) = w.rect.center(); x >= region.x && x <= region.right() && y >= region.y && y <= region.bottom() }).collect();
    let lines = lines_of(&inside);
    let crosses = |s: &Seg, a: f32, b: f32| s.to.min(b) - s.from.max(a) > (b - a) * 0.15;
    let hor: Vec<Seg> = hor.iter().copied().filter(|s| s.at >= region.y - TOL && s.at <= region.bottom() + TOL && crosses(s, region.x, region.right())).collect();
    let ver: Vec<Seg> = ver.iter().copied().filter(|s| s.at >= region.x - TOL && s.at <= region.right() + TOL && s.to.min(region.bottom()) - s.from.max(region.y) > TOL).collect();

    let vx = cluster(ver.iter().map(|s| s.at).collect());
    let mut ruled = false;
    let cols = if let Some(m) = manual {
        let mut c: Vec<f32> = m.iter().copied().filter(|x| *x > region.x && *x < region.right()).collect();
        c.sort_by(f32::total_cmp);
        c.insert(0, region.x);
        c.push(region.right());
        c
    } else if vx.len() >= 3 {
        ruled = true;
        vx
    } else {
        gap_cols(&lines, region)
    };
    let hy = cluster(hor.iter().map(|s| s.at).collect());
    let ruled_rows = hy.len() >= 3;
    let rows: Vec<f32> = if ruled_rows {
        hy
    } else {
        let mut r = vec![region.y];
        for p in lines.windows(2) {
            let bottom = p[0].iter().map(|w| w.rect.bottom()).fold(0.0, f32::max);
            let top = p[1].iter().map(|w| w.rect.y).fold(1.0, f32::min);
            r.push((bottom + top) / 2.0);
        }
        r.push(region.bottom());
        r
    };
    let (nr, nc) = (rows.len() - 1, cols.len() - 1);

    // 병합 셀: 경계에 선이 없으면 이웃 칸과 합친다(선으로 그린 표에서만)
    let mut owner: Vec<(usize, usize, usize, usize)> = vec![]; // r, c, rs, cs
    let mut taken = vec![false; nr * nc];
    for r in 0..nr {
        for c in 0..nc {
            if taken[r * nc + c] {
                continue;
            }
            let mut cs = 1;
            while ruled && c + cs < nc && !taken[r * nc + c + cs] && !covered(&ver, cols[c + cs], rows[r], rows[r + 1]) {
                cs += 1;
            }
            let mut rs = 1;
            while ruled_rows && r + rs < nr && (c..c + cs).all(|k| !taken[(r + rs) * nc + k] && !covered(&hor, rows[r + rs], cols[k], cols[k + 1])) {
                rs += 1;
            }
            for rr in r..r + rs {
                for cc in c..c + cs {
                    taken[rr * nc + cc] = true;
                }
            }
            owner.push((r, c, rs, cs));
        }
    }
    let cells = owner
        .into_iter()
        .map(|(r, c, rs, cs)| {
            let ws: Vec<&Word> = inside.iter().copied().filter(|w| { let (x, y) = w.rect.center(); x >= cols[c] && x < cols[c + cs] + 1e-6 && y >= rows[r] && y < rows[r + rs] + 1e-6 }).collect();
            let text = lines_of(&ws).iter().map(|l| l.iter().map(|w| w.t.as_str()).collect::<Vec<_>>().join(" ")).collect::<Vec<_>>().join("\n");
            Cell { r, c, rs, cs, text }
        })
        .collect();
    Table { cols, n_rows: nr, cells, ruled }
}

/// 숫자로 넣어도 뜻이 바뀌지 않는 값만 (값, 서식). 0으로 시작하는 번호·긴 번호는 글자로 둔다.
pub fn as_number(text: &str) -> Option<(f64, String)> {
    let t = text.trim();
    let (t, pct) = match t.strip_suffix('%') { Some(x) => (x, true), None => (t, false) };
    let body = t.strip_prefix('-').unwrap_or(t);
    let (int, frac) = body.split_once('.').map_or((body, None), |(a, b)| (a, Some(b)));
    let groups: Vec<&str> = int.split(',').collect();
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let grouped = groups.len() > 1;
    if !groups.iter().all(|g| digits(g)) || frac.is_some_and(|f| !digits(f)) || (grouped && (groups[0].len() > 3 || groups[1..].iter().any(|g| g.len() != 3))) {
        return None;
    }
    let n: usize = groups.iter().map(|g| g.len()).sum::<usize>() + frac.map_or(0, str::len);
    if n > 15 || (int.len() > 1 && int.starts_with('0')) {
        return None;
    }
    let mut v: f64 = t.replace(',', "").parse().ok()?;
    let mut fmt = String::from(if grouped { "#,##0" } else { "0" });
    if let Some(f) = frac {
        fmt.push('.');
        fmt.push_str(&"0".repeat(f.len()));
    }
    if pct {
        v /= 100.0;
        fmt.push('%');
    }
    Some((v, fmt))
}

pub fn write_xlsx(tables: &[Table], path: &Path) -> Result<()> {
    use rust_xlsxwriter::{Format, FormatAlign, FormatBorder, Workbook};
    let err = |e: rust_xlsxwriter::XlsxError| Error::internal(format!("엑셀 파일을 만들지 못했습니다: {e}"));
    let mut wb = Workbook::new();
    let ws = wb.add_worksheet();
    let base = Format::new().set_border(FormatBorder::Thin).set_align(FormatAlign::VerticalCenter).set_text_wrap();
    let mut top = 0u32;
    let mut width: Vec<usize> = vec![];
    for t in tables {
        for c in &t.cells {
            let (r, col) = (top + c.r as u32, c.c as u16);
            let num = as_number(&c.text);
            let f = match &num { Some((_, nf)) => base.clone().set_num_format(nf), None => base.clone() };
            if c.rs > 1 || c.cs > 1 {
                ws.merge_range(r, col, r + c.rs as u32 - 1, col + c.cs as u16 - 1, "", &f).map_err(err)?;
            }
            match num {
                Some((v, _)) => ws.write_number_with_format(r, col, v, &f).map_err(err)?,
                None => ws.write_string_with_format(r, col, &c.text, &f).map_err(err)?,
            };
            if c.cs == 1 {
                let w = c.text.lines().map(|l| l.chars().map(|ch| if ch.is_ascii() { 1 } else { 2 }).sum::<usize>()).max().unwrap_or(0);
                if width.len() <= c.c {
                    width.resize(c.c + 1, 8);
                }
                width[c.c] = width[c.c].max(w + 2).min(60);
            }
        }
        top += t.n_rows as u32;
    }
    for (i, w) in width.iter().enumerate() {
        ws.set_column_width(i as u16, *w as f64).map_err(err)?;
    }
    wb.save(path).map_err(err)
}

/// 0~1 사각형을 시계 방향으로 돌린다
fn turn(r: Rect, rot: u16) -> Rect {
    match rot % 360 {
        90 => Rect::new(1.0 - r.bottom(), r.x, r.h, r.w),
        180 => Rect::new(1.0 - r.right(), 1.0 - r.bottom(), r.w, r.h),
        270 => Rect::new(r.y, 1.0 - r.right(), r.h, r.w),
        _ => r,
    }
}

impl Session {
    /// 원본 쪽의 가로·세로선(화면 좌표)
    fn page_rules(&self, page: &Page) -> Result<(Vec<Seg>, Vec<Seg>)> {
        let (mut hor, mut ver) = (vec![], vec![]);
        let PageSrc::Source { source, page: pi } = page.src else { return Ok((hor, ver)) };
        let src = self.sources.get(&source).ok_or_else(|| Error::internal("원본 파일이 닫혔습니다"))?;
        let pg = src.doc.pages().get(pi as i32)?;
        let geom = geom_of(&pg);
        let mut add = |a: (f32, f32), b: (f32, f32)| {
            let r = PdfRect::new_from_values(a.1.min(b.1), a.0.min(b.0), a.1.max(b.1), a.0.max(b.0));
            let r = turn(norm(&r, &geom), page.rot);
            if r.h <= TOL && r.w > TOL * 2.0 {
                hor.push(Seg { at: r.y + r.h / 2.0, from: r.x, to: r.right() });
            } else if r.w <= TOL && r.h > TOL * 2.0 {
                ver.push(Seg { at: r.x + r.w / 2.0, from: r.y, to: r.bottom() });
            }
        };
        for o in pg.objects().iter() {
            let Some(path) = o.as_path_object() else { continue };
            let Ok(m) = path.matrix() else { continue };
            // 얇은 사각형으로 그린 선
            if let Ok(b) = path.bounds() {
                let (l, bt, rt, tp) = (b.left().value, b.bottom().value, b.right().value, b.top().value);
                if tp - bt <= 2.0 && rt - l > 8.0 {
                    add((l, (bt + tp) / 2.0), (rt, (bt + tp) / 2.0));
                    continue;
                }
                if rt - l <= 2.0 && tp - bt > 8.0 {
                    add(((l + rt) / 2.0, bt), ((l + rt) / 2.0, tp));
                    continue;
                }
            }
            let (mut start, mut prev) = (None, None);
            for s in path.segments().transform(m).iter() {
                let p = (s.x().value, s.y().value);
                match s.segment_type() {
                    PdfPathSegmentType::MoveTo => start = Some(p),
                    PdfPathSegmentType::LineTo => {
                        if let Some(q) = prev {
                            add(q, p);
                        }
                        if s.is_close() {
                            if let Some(q) = start {
                                add(p, q);
                            }
                        }
                    }
                    _ => {}
                }
                prev = Some(p);
            }
        }
        Ok((hor, ver))
    }

    /// 여러 쪽의 같은 영역에서 표를 뽑는다. 둘째 쪽부터는 첫 쪽의 열 경계를 따라 이어 붙일 수 있게 한다.
    pub fn extract_tables(&self, doc: u32, page_ids: &[u64], region: Rect, manual: Option<&[f32]>) -> Result<Vec<Table>> {
        if region.w < 0.02 || region.h < 0.01 {
            return Err(Error::invalid("표 영역을 더 크게 끌어 주세요"));
        }
        let mut out: Vec<Table> = vec![];
        for id in page_ids {
            let page = self.find_page(doc, *id)?;
            let words: Vec<Word> = self.page_text(doc, *id)?.words.into_iter().map(|w| Word { rect: turn(w.rect, page.rot), t: w.t }).collect();
            let (hor, ver) = self.page_rules(page)?;
            let inner: Option<Vec<f32>> = match (manual, out.first()) {
                (Some(m), _) => Some(m.to_vec()),
                (None, Some(t)) if !t.ruled => Some(t.cols[1..t.cols.len() - 1].to_vec()),
                _ => None,
            };
            out.push(build(&words, &hor, &ver, &region, inner.as_deref()));
        }
        if out.iter().all(|t| t.cells.iter().all(|c| c.text.is_empty())) {
            return Err(Error::invalid("고른 영역에서 글자를 찾지 못했습니다. 스캔본이면 먼저 글자 인식(OCR)을 적용해 주세요"));
        }
        Ok(out)
    }

    /// 표 영역을 고르는 화면용 쪽 그림(회전 반영, 자르기·보정 없음)
    pub fn table_page_image(&self, doc: u32, page_id: u64, width: u32) -> Result<image::DynamicImage> {
        let mut p = self.find_page(doc, page_id)?.clone();
        p.crop = None;
        p.adjust = None;
        self.render_entry(&p, &crate::render::RenderOpts { width_px: Some(width.clamp(300, 2000)), scale: None, fmt: crate::render::Fmt::Png, quality: 90, overlays: false })
    }
}
