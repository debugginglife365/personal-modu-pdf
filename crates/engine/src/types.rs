//! UI와 주고받는 데이터 구조(docs/API.md §1). 직렬화 이름은 camelCase.
use serde::{Deserialize, Serialize};

/// 정규화 사각형. 0~1, 기본 쪽(고유 회전 적용, 사용자 회전 미적용)의 왼쪽 위 원점.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Rect { x, y, w, h }
    }
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn union(&self, o: &Rect) -> Rect {
        let x = self.x.min(o.x);
        let y = self.y.min(o.y);
        Rect { x, y, w: self.right().max(o.right()) - x, h: self.bottom().max(o.bottom()) - y }
    }
    pub fn intersects(&self, o: &Rect) -> bool {
        self.x < o.right() && o.x < self.right() && self.y < o.bottom() && o.y < self.bottom()
    }
    pub fn center(&self) -> (f32, f32) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
    pub fn clamp01(&self) -> Rect {
        let x = self.x.clamp(0.0, 1.0);
        let y = self.y.clamp(0.0, 1.0);
        Rect { x, y, w: (self.right().clamp(0.0, 1.0) - x).max(0.0), h: (self.bottom().clamp(0.0, 1.0) - y).max(0.0) }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct Margins {
    pub l: f32,
    pub t: f32,
    pub r: f32,
    pub b: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum PageSrc {
    Source { source: u32, page: u32 },
    Blank { w_pt: f32, h_pt: f32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Adjust {
    #[serde(default)]
    pub brightness: f32,
    #[serde(default)]
    pub contrast: f32,
    #[serde(default)]
    pub grayscale: bool,
    #[serde(default)]
    pub threshold: bool,
}

fn black() -> String {
    "#000000".into()
}
fn one() -> f32 {
    1.0
}
fn default_font() -> f32 {
    12.0
}
fn manual() -> MaskOrigin {
    MaskOrigin::Manual
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MaskOrigin {
    Manual,
    Word,
    Pii,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageKind {
    Signature,
    Stamp,
    Image,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextKind {
    Text,
    Date,
    Memo,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum Overlay {
    Mask {
        #[serde(default)]
        id: u64,
        rect: Rect,
        #[serde(default = "black")]
        color: String,
        #[serde(default = "manual")]
        origin: MaskOrigin,
    },
    Image {
        #[serde(default)]
        id: u64,
        rect: Rect,
        image_id: u32,
        #[serde(default = "one")]
        opacity: f32,
        kind: ImageKind,
    },
    Text {
        #[serde(default)]
        id: u64,
        rect: Rect,
        text: String,
        #[serde(default = "default_font")]
        font_size_pt: f32,
        #[serde(default = "black")]
        color: String,
        #[serde(default)]
        bold: bool,
        #[serde(default = "left")]
        align: Align,
        #[serde(default = "text_kind")]
        kind: TextKind,
    },
    Check {
        #[serde(default)]
        id: u64,
        rect: Rect,
        #[serde(default = "black")]
        color: String,
    },
    Highlight {
        #[serde(default)]
        id: u64,
        rect: Rect,
        #[serde(default = "yellow")]
        color: String,
        #[serde(default = "half")]
        opacity: f32,
    },
}
fn left() -> Align {
    Align::Left
}
fn text_kind() -> TextKind {
    TextKind::Text
}
fn yellow() -> String {
    "#ffe600".into()
}
fn half() -> f32 {
    0.4
}

impl Overlay {
    pub fn id(&self) -> u64 {
        match self {
            Overlay::Mask { id, .. }
            | Overlay::Image { id, .. }
            | Overlay::Text { id, .. }
            | Overlay::Check { id, .. }
            | Overlay::Highlight { id, .. } => *id,
        }
    }
    pub fn set_id(&mut self, v: u64) {
        match self {
            Overlay::Mask { id, .. }
            | Overlay::Image { id, .. }
            | Overlay::Text { id, .. }
            | Overlay::Check { id, .. }
            | Overlay::Highlight { id, .. } => *id = v,
        }
    }
    pub fn rect(&self) -> Rect {
        match self {
            Overlay::Mask { rect, .. }
            | Overlay::Image { rect, .. }
            | Overlay::Text { rect, .. }
            | Overlay::Check { rect, .. }
            | Overlay::Highlight { rect, .. } => *rect,
        }
    }
    pub fn set_rect(&mut self, r: Rect) {
        match self {
            Overlay::Mask { rect, .. }
            | Overlay::Image { rect, .. }
            | Overlay::Text { rect, .. }
            | Overlay::Check { rect, .. }
            | Overlay::Highlight { rect, .. } => *rect = r,
        }
    }
    pub fn is_mask(&self) -> bool {
        matches!(self, Overlay::Mask { .. })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    pub id: u64,
    pub src: PageSrc,
    pub rot: u16,
    pub deleted: bool,
    pub crop: Option<Margins>,
    pub adjust: Option<Adjust>,
    pub overlays: Vec<Overlay>,
    pub w_pt: f32,
    pub h_pt: f32,
    pub has_mask: bool,
    /// 문서에 적용한 OCR 단어(쪽 좌표: 회전·자르기 전 0~1). 저장할 때 보이지 않는 글자 층으로 얹는다.
    #[serde(skip)]
    pub ocr: Option<Vec<Word>>,
    /// 화면에 알리는 표시(단어 자체는 화면으로 보내지 않는다)
    #[serde(default)]
    pub has_ocr: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocState {
    pub id: u32,
    pub name: String,
    pub path: Option<String>,
    pub pages: Vec<Page>,
    pub rev: u64,
    pub can_undo: bool,
    pub can_redo: bool,
    pub dirty: bool,
    pub encrypted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocSummary {
    pub id: u32,
    pub name: String,
    pub page_count: usize,
    pub dirty: bool,
    pub rev: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FailedOpen {
    pub path: String,
    pub code: String,
    pub message: String,
    /// 왜 실패했는지 진단 내용(여러 줄). 없을 수 있다.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenResult {
    pub opened: Vec<DocState>,
    pub failed: Vec<FailedOpen>,
    /// 복구해서 열었음 등. 어댑터가 `doc-warning` 이벤트로 알린다.
    #[serde(default)]
    pub warnings: Vec<DocWarning>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocWarning {
    pub doc_id: u32,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Word {
    pub t: String,
    pub rect: Rect,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageText {
    pub has_text_layer: bool,
    pub text: String,
    pub words: Vec<Word>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    pub page_id: u64,
    pub rects: Vec<Rect>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResult {
    pub hits: Vec<SearchHit>,
    pub pages_without_text: Vec<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TocItem {
    pub title: String,
    pub page_id: Option<u64>,
    pub children: Vec<TocItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MaskCandidate {
    pub id: u64,
    pub page_id: u64,
    pub kind: String,
    pub preview: String,
    pub rects: Vec<Rect>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FindResult {
    pub candidates: Vec<MaskCandidate>,
    pub pages_without_text: Vec<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct VerifyReport {
    pub pages_checked: usize,
    pub chars_found: usize,
    pub secrets_found: usize,
    pub ok: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SaveMode {
    Auto,
    Normal,
    SafeImage,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Watermark {
    pub text: String,
    #[serde(default = "wm_size")]
    pub font_size_pt: f32,
    #[serde(default = "gray")]
    pub color: String,
    #[serde(default = "wm_op")]
    pub opacity: f32,
    #[serde(default = "wm_angle")]
    pub angle_deg: f32,
}
fn wm_size() -> f32 {
    60.0
}
fn gray() -> String {
    "#808080".into()
}
fn wm_op() -> f32 {
    0.3
}
fn wm_angle() -> f32 {
    45.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NumPos {
    BottomCenter,
    BottomRight,
    BottomLeft,
    TopCenter,
    TopRight,
    TopLeft,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageNumbers {
    pub position: NumPos,
    #[serde(default = "num_fmt")]
    pub format: String,
    #[serde(default = "one_u")]
    pub start_at: i64,
    #[serde(default = "num_size")]
    pub font_size_pt: f32,
    #[serde(default = "black")]
    pub color: String,
}
fn num_fmt() -> String {
    "{n} / {total}".into()
}
fn one_u() -> i64 {
    1
}
fn num_size() -> f32 {
    10.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Compress {
    Named(CompressName),
    Image {
        #[serde(rename = "imageDpi")]
        image_dpi: u32,
        #[serde(rename = "jpegQuality")]
        jpeg_quality: u8,
    },
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CompressName {
    None,
    Lossless,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Passwords {
    pub user: String,
    pub owner: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveOptions {
    #[serde(default = "auto_mode")]
    pub mode: SaveMode,
    #[serde(default = "dpi200")]
    pub dpi: u32,
    #[serde(default = "q85")]
    pub jpeg_quality: u8,
    #[serde(default)]
    pub flatten_forms: bool,
    #[serde(default)]
    pub strip_hidden: bool,
    #[serde(default)]
    pub watermark: Option<Watermark>,
    #[serde(default)]
    pub page_numbers: Option<PageNumbers>,
    #[serde(default = "no_compress")]
    pub compress: Compress,
    #[serde(default)]
    pub password: Option<Passwords>,
    /// 저장할 문서 정보(제목·작성자 등). 비우면 원본의 정보를 옮기지 않는다(기본).
    #[serde(default)]
    pub info: Option<DocInfo>,
    /// 모든 주석(메모·형광펜·링크 포함)을 지운다
    #[serde(default)]
    pub strip_annotations: bool,
    /// 인쇄·복사·편집 권한 제한(권한 암호 필요)
    #[serde(default)]
    pub permissions: Option<Permissions>,
    /// 다른 PDF를 각 쪽 위·아래에 겹친다
    #[serde(default)]
    pub stamp: Option<PdfStamp>,
}
fn auto_mode() -> SaveMode {
    SaveMode::Auto
}
fn dpi200() -> u32 {
    200
}
fn q85() -> u8 {
    85
}
fn no_compress() -> Compress {
    Compress::Named(CompressName::None)
}

impl Default for SaveOptions {
    fn default() -> Self {
        SaveOptions {
            mode: SaveMode::Auto,
            dpi: 200,
            jpeg_quality: 85,
            flatten_forms: false,
            strip_hidden: false,
            watermark: None,
            page_numbers: None,
            compress: Compress::Named(CompressName::None),
            password: None,
            info: None,
            strip_annotations: false,
            permissions: None,
            stamp: None,
        }
    }
}

/// 문서 정보(PDF Info 사전). 날짜는 PDF 형식(D:YYYYMMDDHHmmSS) 그대로 다룬다.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocInfo {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub subject: String,
    #[serde(default)]
    pub keywords: String,
    #[serde(default)]
    pub creator: String,
    #[serde(default)]
    pub producer: String,
    #[serde(default)]
    pub creation_date: String,
    #[serde(default)]
    pub mod_date: String,
}

/// 소유자 암호로 잠그는 사용 권한. 열기 암호가 비어 있으면 누구나 열 수 있고, 아래 권한만 제한된다.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Permissions {
    pub allow_print: bool,
    pub allow_copy: bool,
    pub allow_edit: bool,
}

/// 다른 PDF의 한 쪽을 저장하는 모든 쪽(또는 첫 쪽) 위·아래에 겹친다
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfStamp {
    pub path: String,
    /// 겹칠 쪽(1부터)
    #[serde(default = "one_page")]
    pub page: usize,
    /// true면 본문 아래(배경), false면 본문 위
    #[serde(default)]
    pub under: bool,
    /// true면 첫 쪽에만
    #[serde(default)]
    pub first_only: bool,
}
fn one_page() -> usize {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveResult {
    pub path: String,
    pub pages: usize,
    pub bytes: u64,
    /// 열었던 원본 파일 크기(파일에서 연 문서만)
    pub original_bytes: Option<u64>,
    pub mode: String,
    pub verify: Option<VerifyReport>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum SplitSpec {
    Selection { page_ids: Vec<u64> },
    Ranges { ranges: String },
    EveryN { n: usize },
    Single,
    MaxSize { max_bytes: u64 },
    /// 북마크(목차) 단계 level 이하 항목마다 한 파일
    Chapters { level: u32 },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SplitPart {
    pub name: String,
    pub page_ids: Vec<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct HiddenReport {
    pub metadata: Vec<String>,
    pub attachments: usize,
    pub annotations: usize,
    pub bookmarks: usize,
    pub has_javascript: bool,
    pub has_open_action: bool,
    pub has_xmp_metadata: bool,
    pub encrypted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageInfo {
    pub image_id: u32,
    pub w_px: u32,
    pub h_px: u32,
}
