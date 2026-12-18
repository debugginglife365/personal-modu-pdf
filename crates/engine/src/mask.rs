//! 마스킹 후보 찾기(단어·개인정보)와 가림상자 적용.
use crate::error::{Error, Result};
use crate::pii::{self, Kind};
use crate::session::Session;
use crate::text::find_literal;
use crate::types::*;

impl Session {
    fn next_cand_ids(&mut self, n: usize) -> Vec<u64> {
        (0..n).map(|_| self.new_id()).collect()
    }

    pub fn mask_find_words(&mut self, doc: u32, words: &[String], case_sensitive: bool) -> Result<FindResult> {
        let words: Vec<&String> = words.iter().filter(|w| !w.trim().is_empty()).collect();
        if words.is_empty() {
            return Err(Error::invalid("가릴 단어를 입력하세요"));
        }
        let pages: Vec<Page> = self.doc(doc)?.pages.iter().filter(|p| !p.deleted).cloned().collect();
        let mut found: Vec<(u64, String, Vec<Rect>)> = vec![];
        let mut no_text = vec![];
        for p in &pages {
            let Some(pc) = self.page_chars(p)? else { continue };
            if !pc.has_text() {
                no_text.push(p.id);
                continue;
            }
            for w in &words {
                for (s, e) in find_literal(&pc, w, case_sensitive) {
                    found.push((p.id, w.to_string(), pc.rects_for(s, e)));
                }
            }
        }
        let ids = self.next_cand_ids(found.len());
        let cands: Vec<MaskCandidate> = found.into_iter().zip(ids).map(|((page_id, t, rects), id)| MaskCandidate { id, page_id, kind: "word".into(), preview: t, rects }).collect();
        self.docs.get_mut(&doc).unwrap().candidates = cands.clone();
        Ok(FindResult { candidates: cands, pages_without_text: no_text })
    }

    pub fn mask_find_pii(&mut self, doc: u32, kinds: &[String], page_ids: Option<&[u64]>) -> Result<FindResult> {
        let kinds: Vec<Kind> = kinds.iter().filter_map(|k| Kind::parse(k)).collect();
        if kinds.is_empty() {
            return Err(Error::invalid("찾을 개인정보 종류를 고르세요"));
        }
        let pages: Vec<Page> = self.doc(doc)?.pages.iter().filter(|p| !p.deleted && page_ids.map(|ids| ids.contains(&p.id)).unwrap_or(true)).cloned().collect();
        let mut found: Vec<(u64, Kind, String, Vec<Rect>)> = vec![];
        let mut no_text = vec![];
        for p in &pages {
            let Some(pc) = self.page_chars(p)? else { continue };
            if !pc.has_text() {
                no_text.push(p.id);
                continue;
            }
            let s = pc.string();
            for (k, a, b, m) in pii::find_all(&s, &kinds) {
                let rects = pc.rects_for(a, b);
                if rects.is_empty() {
                    continue;
                }
                found.push((p.id, k, pii::preview(&m, k), rects));
            }
        }
        let ids = self.next_cand_ids(found.len());
        let cands: Vec<MaskCandidate> = found.into_iter().zip(ids).map(|((page_id, k, preview, rects), id)| MaskCandidate { id, page_id, kind: k.name().into(), preview, rects }).collect();
        self.docs.get_mut(&doc).unwrap().candidates = cands.clone();
        Ok(FindResult { candidates: cands, pages_without_text: no_text })
    }

    pub fn mask_clear_candidates(&mut self, doc: u32) -> Result<()> {
        self.docs.get_mut(&doc).ok_or_else(|| Error::no_doc(doc))?.candidates.clear();
        Ok(())
    }

    /// 후보를 가림상자로 바꾼다(실행 취소 1번). 글자 상자보다 살짝(0.15%) 넓혀 글자 가장자리가 비치지 않게 한다.
    pub fn mask_apply(&mut self, doc: u32, cand_ids: &[u64], color: Option<&str>) -> Result<DocState> {
        let cands: Vec<MaskCandidate> = self.doc(doc)?.candidates.iter().filter(|c| cand_ids.contains(&c.id)).cloned().collect();
        if cands.is_empty() {
            return Err(Error::invalid("선택한 후보가 없습니다"));
        }
        let color = color.unwrap_or("#000000").to_string();
        let mut counter = self.new_id();
        let batch: Vec<(u64, Vec<Overlay>)> = cands
            .iter()
            .map(|c| {
                let origin = if c.kind == "word" { MaskOrigin::Word } else { MaskOrigin::Pii };
                let ovs = c
                    .rects
                    .iter()
                    .map(|r| {
                        let pad = 0.0015;
                        let rect = Rect { x: r.x - pad, y: r.y - pad, w: r.w + 2.0 * pad, h: r.h + 2.0 * pad }.clamp01();
                        counter += 1;
                        Overlay::Mask { id: counter, rect, color: color.clone(), origin }
                    })
                    .collect();
                (c.page_id, ovs)
            })
            .collect();
        self.reserve_ids(counter + 1);
        self.apply_overlay_batch(doc, batch)?;
        self.docs.get_mut(&doc).unwrap().candidates.retain(|c| !cand_ids.contains(&c.id));
        self.state(doc)
    }
}
