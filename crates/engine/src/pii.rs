//! 개인정보 자동 찾기(주민등록번호·전화·이메일·계좌·카드). 형식 일치로 후보를 올리고 최종 판단은 사용자가 한다.
use regex::Regex;
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Rrn,
    Phone,
    Email,
    Account,
    Card,
    Biz,
    License,
    Passport,
}

impl Kind {
    pub fn name(&self) -> &'static str {
        match self {
            Kind::Rrn => "rrn",
            Kind::Phone => "phone",
            Kind::Email => "email",
            Kind::Account => "account",
            Kind::Card => "card",
            Kind::Biz => "biz",
            Kind::License => "license",
            Kind::Passport => "passport",
        }
    }
    pub fn parse(s: &str) -> Option<Kind> {
        Some(match s {
            "rrn" => Kind::Rrn,
            "phone" => Kind::Phone,
            "email" => Kind::Email,
            "account" => Kind::Account,
            "card" => Kind::Card,
            "biz" => Kind::Biz,
            "license" => Kind::License,
            "passport" => Kind::Passport,
            _ => return None,
        })
    }
}

fn re(cell: &'static OnceLock<Regex>, p: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(p).expect("정규식"))
}

// 구분자: 하이픈 계열(-, ‐, ‑, –, —, －), 공백, 점. 줄바꿈은 허용하지 않는다.
const SEP: &str = r"[ \t\-\u{2010}\u{2011}\u{2013}\u{2014}\u{FF0D}.]";

fn rrn_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    // 앞 6자리(생년월일) + 구분자 선택 + 뒤 7자리(성별 1~8 시작). 앞뒤가 숫자에 붙어 있으면 제외.
    re(&R, &format!(r"(?:^|[^0-9])([0-9]{{2}}(?:0[1-9]|1[0-2])(?:0[1-9]|[12][0-9]|3[01]){s}?[1-8][0-9]{{6}})(?:[^0-9]|$)", s = SEP))
}
fn phone_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    // 휴대폰 010/011/016/017/018/019, 서울 02, 지역 0[3-6][1-5], 인터넷전화 070, 대표번호 1[5-9]xx-xxxx, +82 표기
    re(&R, &format!(
        r"(?:^|[^0-9])(\(?(?:\+82{s}?0?|0)(?:1[016-9]|2|3[1-3]|4[1-4]|5[1-5]|50[0-9]?|6[1-4]|70|80)\)?{s}?[0-9]{{3,4}}{s}?[0-9]{{4}}|1[5-9][0-9]{{2}}{s}?[0-9]{{4}})(?:[^0-9]|$)",
        s = SEP
    ))
}
fn email_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    re(&R, r"[A-Za-z0-9._%+\-]+@[A-Za-z0-9\-]+(?:\.[A-Za-z0-9\-]+)*\.[A-Za-z]{2,}")
}
fn account_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    // 구분자로 나뉜 숫자 묶음 3~5개(전체 9~16자리) 또는 붙여 쓴 10~16자리. 은행별 변형(3-6-6, 4-2-6, 3-2-6-1 등)을 모두 받는다.
    re(&R, &format!(r"(?:^|[^0-9])([0-9]{{2,6}}(?:{s}[0-9]{{1,8}}){{2,4}}|[0-9]{{10,16}})(?:[^0-9]|$)", s = r"[\-\u{2010}\u{2011}\u{2013}\u{FF0D} ]"))
}
fn card_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    re(&R, &format!(r"(?:^|[^0-9])([0-9]{{4}}(?:{s}?[0-9]{{4}}){{3}}|3[47][0-9]{{2}}{s}?[0-9]{{6}}{s}?[0-9]{{5}})(?:[^0-9]|$)", s = r"[ \t\-\u{2010}\u{2011}\u{2013}\u{FF0D}]"))
}
fn biz_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    // 사업자등록번호 3-2-5. 검증 숫자가 맞을 때만 사업자번호로 본다(아니면 계좌 후보로 남는다).
    re(&R, r"(?:^|[^0-9])([0-9]{3}[\-\u{2010}\u{2011}\u{2013}\u{FF0D} ][0-9]{2}[\-\u{2010}\u{2011}\u{2013}\u{FF0D} ][0-9]{5})(?:[^0-9]|$)")
}
fn license_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    // 운전면허번호 2-2-6-2
    re(&R, r"(?:^|[^0-9])([0-9]{2}[\-\u{2010}\u{2011}\u{2013}\u{FF0D} ][0-9]{2}[\-\u{2010}\u{2011}\u{2013}\u{FF0D} ][0-9]{6}[\-\u{2010}\u{2011}\u{2013}\u{FF0D} ][0-9]{2})(?:[^0-9]|$)")
}
fn passport_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    // 여권번호: 구형 영문 1자 + 숫자 8자리, 신형 영문 1자 + 숫자 3 + 영문 1 + 숫자 4
    re(&R, r"(?:^|[^A-Za-z0-9])([MSROD](?:[0-9]{8}|[0-9]{3}[A-Z][0-9]{4}))(?:[^A-Za-z0-9]|$)")
}

/// 사업자등록번호 검증 숫자
pub fn biz_checksum_ok(digits: &str) -> bool {
    let d: Vec<u32> = digits.chars().filter_map(|c| c.to_digit(10)).collect();
    if d.len() != 10 {
        return false;
    }
    let w = [1, 3, 7, 1, 3, 7, 1, 3, 5];
    let mut s: u32 = d[..9].iter().zip(w.iter()).map(|(a, b)| a * b).sum();
    s += d[8] * 5 / 10;
    (10 - s % 10) % 10 == d[9]
}

/// 전각 숫자·영문을 반각으로 바꾼다(글자 수는 그대로라 위치가 어긋나지 않는다).
fn halfwidth(t: &str) -> String {
    t.chars()
        .map(|c| match c {
            '\u{FF10}'..='\u{FF19}' => char::from_u32(c as u32 - 0xFF10 + '0' as u32).unwrap_or(c),
            '\u{FF21}'..='\u{FF3A}' => char::from_u32(c as u32 - 0xFF21 + 'A' as u32).unwrap_or(c),
            '\u{FF41}'..='\u{FF5A}' => char::from_u32(c as u32 - 0xFF41 + 'a' as u32).unwrap_or(c),
            '\u{FF0D}' => '-',
            _ => c,
        })
        .collect()
}

pub fn luhn_ok(digits: &str) -> bool {
    let d: Vec<u32> = digits.chars().filter_map(|c| c.to_digit(10)).collect();
    if d.len() < 12 {
        return false;
    }
    let mut sum = 0;
    for (i, v) in d.iter().rev().enumerate() {
        let mut x = *v;
        if i % 2 == 1 {
            x *= 2;
            if x > 9 {
                x -= 9;
            }
        }
        sum += x;
    }
    sum % 10 == 0
}

/// 주민등록번호 뒷 7자리 중 검증 숫자 확인(진짜 번호면 높은 확률로 통과). 후보 표시에는 쓰지 않고 시험·정렬용.
pub fn rrn_checksum_ok(digits: &str) -> bool {
    let d: Vec<u32> = digits.chars().filter_map(|c| c.to_digit(10)).collect();
    if d.len() != 13 {
        return false;
    }
    let w = [2, 3, 4, 5, 6, 7, 8, 9, 2, 3, 4, 5];
    let s: u32 = d[..12].iter().zip(w.iter()).map(|(a, b)| a * b).sum();
    (11 - s % 11) % 10 == d[12]
}

/// (종류, 시작, 끝) 글자 구간(문자 단위 인덱스)
pub fn find_all(text: &str, kinds: &[Kind]) -> Vec<(Kind, usize, usize, String)> {
    let normalized = halfwidth(text);
    let text: &str = &normalized;
    // 바이트 위치 → 글자 위치
    let char_idx: Vec<usize> = text.char_indices().map(|(b, _)| b).collect();
    let to_char = |b: usize| char_idx.partition_point(|x| *x < b);
    let mut out: Vec<(Kind, usize, usize, String)> = vec![];
    let mut taken: Vec<(usize, usize)> = vec![];
    // 우선순위: 이메일 > 주민번호 > 카드 > 전화 > 계좌(애매한 숫자열이라 마지막)
    let order = [Kind::Email, Kind::Rrn, Kind::Card, Kind::Biz, Kind::License, Kind::Passport, Kind::Phone, Kind::Account];
    for k in order {
        if !kinds.contains(&k) {
            continue;
        }
        let (rx, grp) = match k {
            Kind::Email => (email_re(), 0),
            Kind::Rrn => (rrn_re(), 1),
            Kind::Phone => (phone_re(), 1),
            Kind::Account => (account_re(), 1),
            Kind::Card => (card_re(), 1),
            Kind::Biz => (biz_re(), 1),
            Kind::License => (license_re(), 1),
            Kind::Passport => (passport_re(), 1),
        };
        // 겹침 없이 찾으려고 캡처 경계가 숫자에 맞물리는 경우를 위해 한 글자씩 앞으로 이동하며 찾는다
        let mut pos = 0;
        while pos <= text.len() {
            let Some(c) = rx.captures_at(text, pos) else { break };
            let m = c.get(grp).unwrap();
            let (s, e) = (to_char(m.start()), to_char(m.end()));
            pos = m.end().max(pos + 1);
            while !text.is_char_boundary(pos) && pos < text.len() {
                pos += 1;
            }
            if taken.iter().any(|(a, b)| s < *b && *a < e) {
                continue;
            }
            let s_txt = m.as_str().to_string();
            let digits: String = s_txt.chars().filter(|c| c.is_ascii_digit()).collect();
            let ok = match k {
                Kind::Account => digits.len() >= 9 && digits.len() <= 16 && !looks_like_date_or_amount(&s_txt),
                Kind::Card => !s_txt.is_empty(),
                Kind::Biz => biz_checksum_ok(&digits),
                _ => true,
            };
            if !ok {
                continue;
            }
            taken.push((s, e));
            out.push((k, s, e, s_txt));
        }
    }
    out.sort_by_key(|x| x.1);
    out
}

fn looks_like_date_or_amount(s: &str) -> bool {
    // 2026-12-18 같은 날짜, 1,234,567 같은 금액은 점·쉼표 구분이라 이미 제외되지만 하이픈 날짜 방어
    let parts: Vec<&str> = s.split(|c: char| !c.is_ascii_digit()).filter(|p| !p.is_empty()).collect();
    parts.len() == 3 && parts[0].len() == 4 && parts[1].len() <= 2 && parts[2].len() <= 2
}

/// 가운데를 *로 가린 미리보기(앞 2~3글자만 남김)
pub fn preview(s: &str, kind: Kind) -> String {
    let chars: Vec<char> = s.chars().collect();
    let keep = match kind {
        Kind::Email => chars.iter().position(|c| *c == '@').map(|p| p.min(2)).unwrap_or(2),
        Kind::Rrn => 7.min(chars.len()),
        Kind::Passport => 1,
        _ => 3.min(chars.len()),
    };
    chars
        .iter()
        .enumerate()
        .map(|(i, c)| if i < keep || !(c.is_alphanumeric()) { *c } else { '*' })
        .collect::<String>()
        .chars()
        .map(|c| if c == '@' { '@' } else { c })
        .collect()
}
