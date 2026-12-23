# 모두의 PDF — 프런트엔드 API (v0.1.0)

프런트 이식팀은 이 문서만 보고 작업한다. 백엔드가 바뀌면 이 문서를 같이 고친다.
구현 위치: 엔진 `crates/engine`(UI 무관), 명령 어댑터 `src-tauri/src/commands.rs`, URI 스킴 `src-tauri/src/scheme.rs`.

## 0. 공통 규칙

- 호출: `window.__TAURI__.core.invoke("명령_이름", { 인자 })` (`withGlobalTauri: true`). **Rust의 snake_case 인자는 JS에서 camelCase**로 넘긴다(`doc_id` → `docId`). 이 문서의 인자 이름은 JS 쪽 camelCase로 적는다.
- 이벤트 수신: `window.__TAURI__.event.listen("이름", e => e.payload)`.
- **좌표(중요).** 쪽 위의 모든 오버레이·상자는 **정규화 좌표**를 쓴다. `Rect = {x, y, w, h}`, 값은 0~1, 원점은 **기본 쪽(base frame)의 왼쪽 위**. 기본 쪽 = 원본 PDF의 고유 회전(`/Rotate`)이 이미 적용된 모습이며, **사용자가 돌린 `rot`은 포함하지 않는다.** 화면에는 `rot`만큼 시계 방향으로 돌려 보이므로 화면 좌표(u,v) ↔ 기본 쪽 좌표(x,y) 변환은 아래 식을 쓴다(`rot`은 쪽의 `rot`, 단위 도, u·v도 0~1, 화면에 보이는 쪽 기준).
  - 기본 → 화면: rot=0 `(u,v)=(x,y)` / 90 `(1-y, x)` / 180 `(1-x, 1-y)` / 270 `(y, 1-x)`
  - 화면 → 기본: rot=0 `(x,y)=(u,v)` / 90 `(v, 1-u)` / 180 `(1-u, 1-v)` / 270 `(1-v, u)`
  - 사각형은 두 모서리를 변환한 뒤 min/max로 정규화한다.
  - 여백 자르기(`crop`)가 있으면 기본 쪽 좌표는 **자르기 전 전체 쪽** 기준이다(오버레이는 자른 뒤에도 같은 자리에 붙어 있다). 화면에 보이는 영역은 `crop`만큼 안쪽이다. 렌더 이미지는 이미 잘려 있으므로 UI가 `crop`으로 오프셋·비율을 보정한다.
- **쪽 식별자**는 인덱스가 아니라 **쪽 id(`pageId`, 정수)**. 순서가 바뀌어도 변하지 않는다. 문서 안 순서는 `pages` 배열 순서다.
- **되돌리기**: 쪽 목록·오버레이를 바꾸는 명령은 모두 문서별 실행 취소 기록에 쌓이고 `undo`/`redo`로 되돌린다. 기록은 메모리의 참조(쪽 목록)만 담아 가볍다.
- **원본 보호**: 저장은 항상 새 파일. 열려 있는 원본 경로와 같은 곳에 쓰면 `WOULD_OVERWRITE_SOURCE`.
- **파일 접근**: 앱은 **사용자가 고른 경로만** 읽고 쓴다. 경로를 얻는 방법은 (a) `pick_open_files`/`pick_save_path`/`pick_folder` (Rust가 OS 대화상자를 띄움), (b) 파일 끌어놓기(`files-dropped` 이벤트), (c) 실행 인자·PDF 연결(`open-paths` 이벤트). 이 외 경로를 명령에 넣으면 `PATH_NOT_ALLOWED`.
- **끌어놓기와 창 설정**: Windows에서 OS 파일 끌어놓기를 받으려면 `dragDropEnabled: true`가 필요하고, 이때 **웹의 HTML5 드래그(draggable, dragstart)는 동작하지 않는다.** 쪽 순서 바꾸기·서명 배치 등 화면 안 끌기는 반드시 **포인터 이벤트**(pointerdown/move/up)로 구현한다(시안도 그렇다).
- **오류**: 모든 명령은 실패 시 `{ code, message, detail? }` 객체로 reject한다. `message`는 사용자에게 보여 줄 수 있는 한국어 문장이다.

| code | 뜻 | UI 처리 |
|---|---|---|
| PASSWORD_REQUIRED | 암호 PDF. `detail`=경로 | 암호 입력창 → `open_documents`에 `passwords[경로]` 넣어 재시도 |
| PASSWORD_WRONG | 암호 틀림 | 다시 입력 |
| FILE_NOT_FOUND / IO | 파일 없음·읽기쓰기 실패 | 메시지 표시 |
| CORRUPT | 손상돼 복구도 실패(`detail`에 단계별 진단) | 실패 화면에 진단 표시 |
| NOT_PDF | 파일 어디에도 `%PDF-`가 없음(문서 암호화·다른 형식) | 실패 화면에 맨 앞 바이트 표시 |
| QPDF_BLOCKED | 복구 도구(qpdf.exe) 실행이 막힘(보안 프로그램 등) | 실패 화면 + 환경 점검 안내 |
| UNSUPPORTED_SECURITY | PDF 엔진이 지원하지 않는 보안 방식 | 메시지 표시 |
| PATH_NOT_ALLOWED | 사용자가 고르지 않은 경로 | 버그. 대화상자부터 거치게 |
| WOULD_OVERWRITE_SOURCE | 열린 원본에 덮어쓰기 시도 | 다른 이름 안내 |
| NO_SUCH_DOC / NO_SUCH_PAGE / NO_SUCH_OVERLAY / NO_SUCH_IMAGE | 잘못된 id | 버그 |
| INVALID_ARG | 인자 오류. `message`에 이유 | 표시 |
| QPDF_MISSING | qpdf 실행 파일 없음(암호·최적화 기능) | 안내 |
| PDFIUM_MISSING | pdfium 라이브러리 없음 | 설치 손상 안내 |
| CONFIRM_REQUIRED | 외부 전송을 확인 없이 실행하려 함 | 경고창을 거쳐 `confirmed: true` |
| OCR_UNAVAILABLE / OCR_LANG_MISSING | OCR 엔진 사용 불가·한국어 언어 팩 없음 | 설치 안내 |
| NETWORK | 외부 호출 실패 | 메시지 표시 |
| TOO_LARGE | 렌더 크기 한도 초과 | 배율 낮추기 |
| CANCELLED | 사용자가 취소 | 무시 |
| INTERNAL | 예상 못 한 오류 | 메시지 표시 |

## 1. 데이터 구조

```ts
type Rect = { x: number, y: number, w: number, h: number };      // 0~1, 기본 쪽 기준 (위 좌표 규칙)
type Margins = { l: number, t: number, r: number, b: number };   // 0~1, 기본 쪽 비율

type PageSrc =
  | { kind: "source", source: number, page: number }   // 열린 파일(source)의 원본 쪽 번호(0부터)
  | { kind: "blank", wPt: number, hPt: number };       // 빈 쪽

type Adjust = { brightness: number,   // -1..1
                contrast: number,     // -1..1
                grayscale: boolean,
                threshold: boolean }; // true면 흑백 2값화(스캔 문서용)

type Overlay =
  | { type: "mask",      id: number, rect: Rect, color: string /* #rrggbb, 기본 #000000 */, origin: "manual"|"word"|"pii" }
  | { type: "image",     id: number, rect: Rect, imageId: number, opacity: number /* 0~1 */, kind: "signature"|"stamp"|"image" }
  | { type: "text",      id: number, rect: Rect, text: string, fontSizePt: number, color: string, bold: boolean,
                         align: "left"|"center"|"right", kind: "text"|"date"|"memo" }
  | { type: "check",     id: number, rect: Rect, color: string }
  | { type: "highlight", id: number, rect: Rect, color: string, opacity: number };
// 새 오버레이를 만들 때 id는 0으로 보낸다. 서버가 부여해 돌려준다.

type Page = {
  id: number,                 // 쪽 id
  src: PageSrc,
  rot: 0 | 90 | 180 | 270,    // 사용자가 돌린 각도(시계 방향)
  deleted: boolean,           // 삭제 표시(복원 가능). 저장·내보내기에서는 제외
  crop: Margins | null,
  adjust: Adjust | null,
  overlays: Overlay[],
  wPt: number, hPt: number,   // 기본 쪽 크기(pt, 자르기·rot 미적용)
  hasMask: boolean            // overlays에 mask가 있는지(저장 방식 안내용)
};

type DocState = {
  id: number, name: string, path: string | null,
  pages: Page[],
  rev: number,                // 바뀔 때마다 증가. 렌더 URL 캐시 버스터
  canUndo: boolean, canRedo: boolean, dirty: boolean,
  encrypted: boolean
};

type DocSummary = { id: number, name: string, pageCount: number, dirty: boolean, rev: number };
```

## 2. 문서 열기·닫기·목록

| 명령 | 인자 | 반환 | 오류 |
|---|---|---|---|
| `pick_open_files` | `kind: "pdf"\|"image"\|"any"`, `multiple: boolean` | `string[]` (취소 시 빈 배열). 고른 경로는 허용 목록에 등록됨 | |
| `pick_save_path` | `suggestedName: string`, `ext: "pdf"\|"txt"\|"png"\|"jpg"` | `string \| null` | |
| `pick_folder` | | `string \| null` | |
| `open_documents` | `paths: string[]`, `passwords?: {[path]: string}` | `{ opened: DocState[], failed: {path, code, message, detail?}[] }` | PASSWORD_REQUIRED는 `failed`에 담김(전체 실패로 만들지 않음) |
| `list_documents` | | `DocSummary[]` | |
| `get_document` | `docId` | `DocState` | NO_SUCH_DOC |
| `close_document` | `docId` | `void` | |

- 손상 PDF는 PDFium이 못 열면 qpdf로 복구한 뒤 다시 연다(복구한 파일은 메모리로만 다룸). 복구했으면 `DocState`에 반영되고 이벤트 `doc-warning {docId, message}`로 알린다.
- 열린 파일은 닫아도 원본 파일을 바꾸지 않는다.

## 3. 쪽 편집 (모두 실행 취소 대상, 반환은 갱신된 `DocState`)

| 명령 | 인자 | 설명 |
|---|---|---|
| `pages_set_deleted` | `docId, pageIds: number[], deleted: boolean` | Delete 키(삭제)·복원 |
| `pages_rotate` | `docId, pageIds, delta: 90\|-90\|180` | R / Shift+R |
| `pages_move` | `docId, pageIds, beforePageId: number\|null` | 선택 쪽들을 `beforePageId` 앞으로(null=맨 뒤). 선택 쪽의 상대 순서 유지 |
| `pages_duplicate` | `docId, pageIds` | 각 선택 묶음 바로 뒤에 복제. 오버레이도 복제(새 id) |
| `pages_insert_blank` | `docId, beforePageId: number\|null, count: number, size: "a4"\|"letter"\|"same"\|{wPt,hPt}, likePageId?: number` | 빈 쪽 넣기 |
| `pages_insert_from_doc` | `docId, beforePageId: number\|null, fromDocId: number, pageIds?: number[]` | 다른 열린 문서의 쪽을 이 위치에 합치기(원본 문서는 그대로) |
| `pages_copy` | `docId, pageIds` | 쪽 복사. 앱 안에 보관하고 Windows 클립보드에도 PDF로 싣는다(`ModuPDF.Pages.v1`). 반환 `{count, shared}` |
| `pages_paste` | `docId, beforePageId: number\|null` | 복사한 쪽 넣기. 같은 창 복사는 가림상자·서명을 계속 고칠 수 있고, 다른 창에서 온 것은 저장한 PDF처럼 굳어 있다. 없으면 `CLIPBOARD_EMPTY` |
| `pages_insert_files` | `docId, beforePageId: number\|null, paths: string[], passwords?` | 파일을 바로 이 위치에 합치기(끌어놓기 "이 위치에 합치기") |
| `pages_crop` | `docId, pageIds, crop: Margins\|null` | 여백 자르기(null=해제). 각 쪽은 자기 쪽 기준 비율 |
| `pages_adjust` | `docId, pageIds, adjust: Adjust\|null` | 스캔본 대비·밝기 |
| `undo` / `redo` | `docId` | `DocState` |
| `pages_reverse` | `docId` | 보이는 쪽의 순서를 거꾸로(삭제된 쪽은 제자리). 실행 취소 1번 |
| `documents_merge` | `docIds: number[], name: string, interleave?: boolean, reverseSecond?: boolean` | 문서들을 순서대로 이어 **새 문서**로 만듦(합치기 대화상자). `interleave`는 문서 2개를 앞면·뒷면 번갈아(양면 스캔), `reverseSecond`는 두 번째 문서를 거꾸로 읽음. 원본 문서는 유지 |

## 4. 오버레이 (가림상자·서명·도장·날짜·체크·글자·형광펜·이미지)

| 명령 | 인자 | 반환 |
|---|---|---|
| `image_register` | `dataBase64: string` (PNG/JPEG, 작은 서명·도장 이미지 전용) | `{ imageId, wPx, hPx }` |
| `image_register_file` | `path` (허용 경로) | 같음 |
| `image_prepare` | `imageId, removeWhite: boolean, threshold: number(0~255, 기본 235), trim: boolean` | 새 `{ imageId, wPx, hPx }` — 서명 스캔의 흰 배경을 투명하게, 여백 자르기 |
| `overlay_add` | `docId, pageId, overlay`(id=0) | `Overlay`(id 부여됨) |
| `overlay_update` | `docId, pageId, overlay`(id 포함, 전체 교체) | `Overlay` |
| `overlay_remove` | `docId, pageId, overlayId` | `void` |
| `overlay_repeat` | `docId, pageId, overlayId, target: "all"\|"odd"\|"even"\|number[]` | `number[]` 복사된 쪽 id들(같은 쪽 크기 비율 기준 같은 위치). 모든 쪽 반복 |
| `overlay_clear` | `docId, pageId, onlyMasks?: boolean` | `number` 지운 개수. 한 번의 실행 취소 단위. 지울 것이 없으면 `NO_SUCH_OVERLAY` |
| `overlay_get_images` | | `{ [imageId]: {wPx,hPx} }` — 세션에 등록된 이미지 크기 |

- 가림 색 `color`는 `#rrggbb` 또는 `"mosaic"`(모자이크: 불투명한 회색 체크 무늬. 아래 글자가 비치지 않고 안전 저장에서도 그대로 그려진다).
- 이미지 비트맵 자체는 `modupdf://image/<imageId>`로 가져온다(§8).
- 오버레이는 저장 전까지 메모리에만 있고, 서명 이미지는 디스크에 쓰이지 않는다(보관함 제외).
- `text`의 `rect`는 글자 상자다. 글꼴은 Windows 맑은 고딕(없으면 동봉 글꼴)로 PDF에 포함된다. 줄바꿈은 `\n`.

## 5. 서명 보관함 (이 PC에만, DPAPI 암호화)

위치 `%LOCALAPPDATA%\ModuPDF\vault\`. 로밍 폴더 사용 금지. 내보내기·동기화 없음.

| 명령 | 인자 | 반환 |
|---|---|---|
| `vault_list` | | `{ id: string, name: string, kind: "signature"\|"stamp", createdAt: number(ms), wPx, hPx }[]` |
| `vault_add` | `name, kind, dataBase64: string` | 항목 |
| `vault_add_from_file` | `name, kind, path` | 항목 |
| `vault_rename` | `id, name` | 항목 |
| `vault_delete` | `id` | `void` |
| `vault_clear` | | `number` 지운 개수 |
| `vault_use` | `id` | `{ imageId, wPx, hPx }` — 세션 메모리에 복호화해 올림. 이후 `overlay_add`의 `imageId`로 사용 |
| `vault_status` | | `{ protected: boolean, dir: string, count: number }` — `protected=false`면 DPAPI를 못 쓰는 환경(보관함 비활성) |

보관함 썸네일은 `modupdf://vault/<id>`(복호화해 PNG로 응답, 디스크 임시파일 없음).

## 6. 보기·검색·목차·글자

| 명령 | 인자 | 반환 |
|---|---|---|
| `page_text` | `docId, pageId` | `{ hasTextLayer: boolean, text: string, words: { t: string, rect: Rect }[] }` — `rect`는 **기본 쪽 좌표**(오버레이와 같은 규칙). 글자 선택 레이어용 |
| `search_text` | `docId, query, caseSensitive?: boolean` | `{ hits: { pageId, rects: Rect[] }[], pagesWithoutText: number[] }` 삭제된 쪽 제외 |
| `get_toc` | `docId` | `{ title: string, pageId: number\|null, children: [...] }[]` (원본 북마크 중 현재 쪽 목록에 있는 쪽으로 연결) |
| `scan_text_layers` | `docId` | `{ pageId, hasText }[]` 글자층 유무 |
| `doc_to_text` | `docId, pageIds?: number[], path` | `{ chars: number, pagesWithoutText: number }` PDF→텍스트 txt 저장(UTF-8) |

## 7. 마스킹 (개인정보 가리기)

모든 가림상자는 `type: "mask"` 오버레이다. 마스킹이 하나라도 있는 문서는 기본적으로 **안전 방식**으로 저장된다(§9).

| 명령 | 인자 | 반환 |
|---|---|---|
| `mask_find_words` | `docId, words: string[], caseSensitive?` | `{ candidates: MaskCandidate[], pagesWithoutText: number[] }` |
| `mask_find_pii` | `docId, kinds: ("rrn"\|"phone"\|"email"\|"account"\|"card"\|"biz"\|"license"\|"passport")[], pageIds?: number[]` | 같음. `kind`별 후보 |
| `mask_apply` | `docId, candidateIds: number[], color?: string` | `DocState` — 후보를 가림상자로 바꿈(실행 취소 1번에 전체) |
| `mask_clear_candidates` | `docId` | `void` |
| `verify_saved` | `path, password?: string` | `VerifyReport` — 이미 저장된 파일의 글자 재추출 검사(수동 확인용) |

```ts
type MaskCandidate = {
  id: number, pageId: number, kind: "word"|"rrn"|"phone"|"email"|"account"|"card",
  preview: string,         // 가운데를 *로 가린 미리보기(예: 900101-1******)
  rects: Rect[]            // 한 줄당 하나(여러 줄에 걸치면 여럿)
};
type VerifyReport = { pagesChecked: number, charsFound: number, secretsFound: number, ok: boolean };
```

- 글자층이 없는 스캔 쪽은 후보를 만들 수 없다. `pagesWithoutText`에 그 쪽 id를 담아 돌려주므로 UI는 "찾지 못함(스캔 쪽)"으로 표시하고 손으로 가리게 안내한다.
- 개인정보 형식: 주민등록번호(하이픈·공백·없음), 전화(휴대폰·지역번호·대표번호, 하이픈·공백·점), 이메일, 계좌(은행별 변형 다수, 최소 3묶음·9자리 이상), 카드(16자리, Luhn은 후보 표시용으로 `preview`에 `✓` 없음 — 단순 형식 일치도 후보로 올림).

## 8. 렌더링: URI 스킴

대용량은 JSON·base64로 보내지 않고 사용자 정의 스킴으로 이미지 바이트를 받는다.
Windows(WebView2)에서는 `http://modupdf.localhost/…`, 그 외 `modupdf://…`. UI는 `const base = navigator.userAgent.includes("Windows") ? "http://modupdf.localhost" : "modupdf://localhost"` 형태로 만든다.

| 경로 | 쿼리 | 응답 |
|---|---|---|
| `/page/<docId>/<pageId>` | `w=<픽셀 가로>` 또는 `s=<배율, 1.0=72dpi>`(둘 중 하나, 기본 s=1.5), `fmt=png\|jpg`(기본 jpg, 글자 선명도 필요 시 png), `q=1~100`(jpg, 기본 85), `ov=0\|1`(오버레이·워터마크 미리보기 포함, 기본 0), `v=<rev>`(캐시 버스터) | 사용자 `rot`·`crop`·`adjust`가 반영된 이미지. 가로·세로는 화면에 보이는 방향 기준 |
| `/thumb/<docId>/<pageId>` | `w=<가로 px>`(기본 160), `v` | 썸네일(JPEG, 캐시됨). 오버레이 포함 |
| `/image/<imageId>` | | 등록된 이미지(PNG) |
| `/vault/<id>` | | 보관함 항목 PNG |

- 상한: 한 이미지 가로·세로 8192px, 면적 4천만 px. 넘으면 400(`TOO_LARGE`).
- 응답 헤더 `Cache-Control: no-store`는 쓰지 않는다. `v`가 바뀌면 새로 렌더한다. 문서가 바뀌면 썸네일 캐시는 해당 쪽만 무효화된다.
- 렌더는 PDFium 한 개를 순서대로 쓰므로 한 번에 너무 많이 요청하지 말고(뷰포트 근처만, 지연 로딩) 이미지 로드를 화면에 보이는 쪽부터 한다.

## 9. 저장·내보내기

```ts
type SaveOptions = {
  mode: "auto" | "normal" | "safe_image",  // auto: 마스킹이 있으면 safe_image, 없으면 normal (기본)
  dpi: number,               // safe_image 해상도(기본 200, 72~600)
  jpegQuality: number,       // safe_image JPEG 품질(기본 85)
  flattenForms: boolean,     // 양식(폼) 평면화
  stripHidden: boolean,      // 메타데이터·첨부·주석·스크립트·북마크 제거(safe_image는 항상 제거)
  watermark: null | { text: string, fontSizePt: number, color: string, opacity: number, angleDeg: number },
  pageNumbers: null | { position: "bottom_center"|"bottom_right"|"bottom_left"|"top_center"|"top_right"|"top_left",
                        format: string /* 예 "{n} / {total}" */, startAt: number, fontSizePt: number, color: string },
  compress: "none" | "lossless" | { imageDpi: number, jpegQuality: number },  // lossless=qpdf, 아니면 쪽을 이미지로 다시 만듦
  password: null | { user: string, owner: string }   // 암호 설정(AES-256, qpdf)
};
type SaveResult = {
  path: string, pages: number, bytes: number, mode: "normal"|"safe_image",
  verify: VerifyReport | null,   // safe_image이고 가림상자가 있었으면 글자 재추출 검사 결과(charsFound=0이어야 정상)
  warnings: string[]
};
```

| 명령 | 인자 | 반환 |
|---|---|---|
| `save_document` | `docId, path, options: SaveOptions, pageIds?: number[]` | `SaveResult` — `pageIds`를 주면 그 쪽만 저장(쪽 추출). 삭제된 쪽 제외 |
| `split_plan` | `docId, spec: SplitSpec` | `{ parts: { name: string, pageIds: number[] }[] }` 미리보기(파일 크기 방식은 실제 저장 크기를 재서 계산) |
| `split_save` | `docId, spec, dir, options: SaveOptions` | `{ files: SaveResult[] }`, 진행은 이벤트 `job-progress` |
| `images_to_document` | `paths: string[], pageSize: "fit"\|"a4"\|"letter", marginPt: number, name: string` | `DocState` 이미지(PNG/JPEG/BMP/GIF/WebP 등)를 쪽으로 가진 새 문서 |
| `doc_to_images` | `docId, pageIds?, dir, format: "png"\|"jpg", dpi` | `{ files: string[] }` 이름 `원본이름_001.png` |
| `blank_detect` | `docId, inkThreshold?: number(기본 0.0004)` | `number[]` 거의 비어 있는(글자·그림 없는) 쪽 id. 삭제는 `pages_set_deleted` |
| `nup_document` | `docId, pageIds?, cols, rows, pageSize: "a4"\|"letter"\|"same", landscape: boolean, name` | `DocState` 모아찍기 결과 새 문서 |
| `inspect_hidden` | `docId` 또는 `path` | `{ metadata: string[], attachments: number, annotations: number, bookmarks: number, hasJavascript: boolean, hasOpenAction: boolean, hasXmpMetadata: boolean, encrypted: boolean }` 숨은 요소 목록(열린 문서는 원본 소스 기준) |
| `print_pages` | `docId, pageIds?` | `void` 인쇄 대화상자(WebView 인쇄). UI는 인쇄 전용 레이아웃에 `/page/...?s=2&ov=1` 이미지를 쓴다. Windows 확인 필요 |

```ts
type SplitSpec =
  | { kind: "selection", pageIds: number[] }           // 선택 쪽 추출 → 1개
  | { kind: "ranges",    ranges: string }              // "1-3,5,7-9" (쪽 번호는 삭제된 쪽을 뺀 1부터), 범위마다 파일 1개
  | { kind: "every_n",   n: number }                   // N쪽마다
  | { kind: "single" }                                 // 낱장
  | { kind: "max_size",  maxBytes: number };           // 파일 크기 이하로
```

저장 중 이벤트 `job-progress { job: string, done: number, total: number, label: string }`.

## 10. OCR (2단계: 계획 → 확인 후 실행)

```ts
type OcrEngineConfig =
  | { engine: "windows", lang?: string /* 기본 "ko" */ }
  | { engine: "local_http", baseUrl: string /* 예 http://localhost:11434 */, model: string }
  | { engine: "claude", model?: string /* 기본 claude-sonnet-5-5 */ }
  | { engine: "codex" };

type OcrPlan = {
  planId: string,
  engine: string,
  external: boolean,           // true면 문서 내용이 이 PC 밖으로 나감 → 반드시 경고·확인
  destination: string,         // "api.anthropic.com" / "http://192.168.0.5:11434" / "Codex CLI (OpenAI 서버로 전송될 수 있음)" / "이 PC"
  pageIds: number[],
  totalPixels: number, estimatedImageBytes: number,
  warnings: string[]           // 요금·한도·중요정보 유출 경고 문구(UI가 그대로 보여 줌)
};
type OcrResult = {
  resultId: string, engine: string,
  pages: { pageId: number, text: string, words?: { t: string, rect: Rect }[] }[],   // words는 단어 상자를 주는 엔진만(windows)
  failures: { pageId: number, message: string }[]
};
```

| 명령 | 인자 | 반환 |
|---|---|---|
| `ocr_engines` | | `{ engine, available: boolean, external: boolean, reason?: string }[]` 사용 가능 여부(Windows 한국어 언어 팩, codex가 PATH에 있는지 등) |
| `ocr_set_api_key` | `apiKey: string` | `void` — **메모리에만** 보관, 앱 종료 시 폐기. 저장·로그·설정 파일에 쓰지 않음 |
| `ocr_clear_api_key` | | `void` |
| `ocr_plan` | `docId, pageIds?: number[], config: OcrEngineConfig, dpi?: number(기본 200)` | `OcrPlan`. 아직 아무것도 보내지 않음. `localhost`/`127.0.0.1`/`::1`이 아닌 `local_http` 주소는 `external=true` |
| `ocr_run` | `planId, confirmed: boolean` | `OcrResult`. `external=true`인데 `confirmed=false`면 `CONFIRM_REQUIRED`. 진행 이벤트 `ocr-progress { planId, done, total }`. 계획의 `pageIds`만 처리 |
| `ocr_save_text` | `resultId, path` | `void` txt 저장(허용 경로) |
| `ocr_apply` | `resultId, docId` | `{ doc: DocState, applied, skipped }` — 단어 상자가 있는 OCR 결과를 열린 문서에 적용(원본 쪽 그대로, 저장 때 보이지 않는 글자층만 얹음). 이미 글자가 있는 쪽은 건너뜀, 한 단계로 되돌릴 수 있고 쪽에는 `hasOcr` 표시만 옴. 가림상자가 있는 쪽은 저장 때 글자층을 넣지 않음 |
| `ocr_save_searchable_pdf` | `resultId, docId, path, dpi?` | `SaveResult` — 단어 상자가 있는 결과(windows 엔진)로 이미지 쪽 + 보이지 않는 글자층 PDF 생성(원본 쪽을 이미지로 다시 만들며 가림상자도 반영) |
| `ocr_discard` | `resultId` | `void` 결과 메모리 폐기 |

- 외부 엔진 UI 규칙: `OcrPlan.external`이면 `warnings`를 그대로 띄우고 보낼 쪽 미리보기(`/page/...`)를 보여 주며, **먼저 마스킹하기**를 권한 뒤 사용자가 확인하면 `confirmed: true`로 실행.
- API 키는 Claude 엔진에서만 쓰며, 설정 저장 안 함. Claude **구독 로그인 방식은 지원하지 않는다**.
- Codex 엔진은 PATH의 `codex`를 `codex exec`로 호출한다. 로그인 정보는 앱이 읽지 않는다.

## 11. 설정

`%LOCALAPPDATA%\ModuPDF\settings.json`(문서·서명 정보 없음).

| 명령 | 인자 | 반환 |
|---|---|---|
| `settings_get` | | `Settings` |
| `settings_set` | `settings: Settings` (전체 교체) | `Settings` |

```ts
type Settings = {
  checkUpdatesOnStart: boolean,   // 기본 true — 시작 때 "확인만 하고 알림". 자동 설치 안 함
  theme: "system"|"light"|"dark",
  viewMode: "continuous"|"single"|"two",
  defaultDpi: number,             // 안전 저장 기본 200
  ocr: { engine: "windows"|"local_http"|"claude"|"codex", localBaseUrl: string, localModel: string, claudeModel: string },
  recentFiles: string[]           // 파일 경로(문서 내용 아님). 최대 10개, "목록 지우기" 제공 필요
};
```

## 12. 업데이트 (GitHub Releases, 사용자가 버튼을 눌러야만)

내려받기와 설치는 **두 단계이고 둘 다 사용자가 버튼을 눌러야** 한다. UI는 시작 때 `update_check`만 부르고(설정이 켜져 있을 때, 이벤트 리스너를 단 뒤), 새 버전이 있으면 위쪽 "업데이트" 버튼만 보여 준다.

| 명령 | 인자 | 반환 |
|---|---|---|
| `update_check` | | `{ available: boolean, currentVersion: string, version?: string, notes?: string, date?: string }`. 저장소가 정해지지 않은 빌드(`OWNER/REPO`)는 `INVALID_ARG` → UI는 오류를 띄우지 않고 "업데이트 확인을 사용할 수 없음"만 보여 준다 |
| `update_download` | | `void` — 사용자가 "지금 업데이트"를 눌렀을 때만. 내려받아 메모리에 보관(설치 안 함). 진행 이벤트 `update-progress { downloaded, total }` |
| `update_install` | | `void` — 사용자가 "설치하고 다시 시작"을 눌렀을 때만. 서명 검증 후 설치하고 앱 재시작. 내려받은 것이 없으면 `INVALID_ARG`. **저장하지 않은 문서가 있으면 UI가 호출하지 않는다** |
| `app_info` | | `{ version, os, pdfium: string, qpdf: string \| null, repo: string }` |
| `open_releases_page` | | `void` 릴리스 목록 열기(OS 기본 브라우저). 저장소 미설정이면 `INVALID_ARG` |

- 업데이트 요청에는 버전·OS 정보만 가며 문서·서명·파일 이름은 실리지 않는다.
- 시작 시 확인 결과는 UI가 `update_check`로 직접 받는다. (엔진의 `check_on_start`는 이벤트 유실 때문에 쓰지 않는다. `update-available` 이벤트는 호환용으로 남아 있다.)

## 13. 이벤트 요약

| 이벤트 | payload | 시점 |
|---|---|---|
| `files-dropped` | `{ paths: string[], x: number, y: number }` (창 기준 논리 px) | OS에서 파일을 끌어다 놓음. 경로는 이미 허용 목록에 등록됨. 어디에 놓였는지는 UI가 x,y로 판단(새 탭/이 위치에 합치기) |
| `drag-hover` | `{ over: boolean }` | 파일을 끌어 창 위에 올림/나감(드롭 존 표시) |
| `drag-over` | `{ x, y }` (창 기준 논리 px) | 파일을 끌어 창 위에서 움직이는 동안. UI가 "이 위치에 합치기" 삽입선을 미리 보여 줌 |
| `open-paths` | `{ paths: string[] }` | 실행 인자·PDF 연결로 열기 |
| `doc-warning` | `{ docId, message }` | 복구해서 열었음 등 |
| `job-progress` | `{ job, done, total, label }` | 저장·분할·변환 |
| `ocr-progress` | `{ planId, done, total }` | OCR |
| `update-available` | `{ version, notes }` | 시작 시 확인 |
| `update-progress` | `{ downloaded, total }` | 설치 파일 받는 중 |

## 14. 네트워크 정책(앱 전체)

허용되는 외부 접속은 두 가지뿐이다: (a) 업데이트 확인·내려받기(GitHub Releases), (b) 사용자가 `ocr_run(confirmed:true)`로 확정한 외부 OCR 호출. WebView의 CSP(`connect-src`)는 `ipc:`·`modupdf:`만 허용하므로 **프런트 코드에서 `fetch`로 외부 주소를 부르면 막힌다.** 외부 글꼴·CDN·분석 스크립트 금지, 모든 자원은 `ui/` 안에 포함한다.

## 15. 구현 메모(어댑터에서 정해진 것)
- `take_launch_paths`: `void -> string[]` 실행 인자·PDF 연결로 들어온 경로(한 번 받으면 비워짐). 이벤트 `open-paths`를 놓쳤을 때 시작 시 한 번 부른다.
- `ocr_discard { resultId }`: 보관 중인 OCR 결과 폐기. `ocr_save_text`는 어댑터에서 `ocr_text`로 받아 파일로 쓴다.
- 경로를 받는 모든 명령은 `pick_*` 대화상자·끌어놓기·실행 인자로 등록된 경로만 허용하고 나머지는 `PATH_NOT_ALLOWED`. `open_documents`는 허용되지 않은 경로를 `failed`에 담아 돌려준다(예외를 던지지 않음).
- `allow_recent { path }`: 설정의 `recentFiles`에 있는 경로만 다시 "사용자가 고른 것"으로 허용한다(허용 목록은 저장되지 않으므로 최근 파일 다시 열기에 필요).
- `save_document`에 `pageIds`를 주면(쪽 추출) 문서를 "저장됨"으로 바꾸지 않는다.
- 디버그 빌드 + `MODUPDF_E2E_JS` 환경 변수일 때만 열리는 개발용 명령: `debug_allow {files, dirs}`, `debug_shot {name}`, `debug_log {msg}`, `debug_exit`. 이때 `pick_save_path`·`pick_folder`는 `MODUPDF_E2E_DIR` 안의 경로를 대화상자 없이 돌려준다. 릴리스 빌드에서는 항상 `PATH_NOT_ALLOWED`.
- UI 이식 때 `ui/selftest.js`와 `debug_selftest`/`debug_report` 사용은 끝났다.


## 16. 열기 실패 진단·환경 점검 (0.1.4)

- 열기 순서: ① 파일 맨 앞·뒤 분석(`diag::probe`) → `%PDF-`가 없으면 즉시 `NOT_PDF` → ② pdfium → ③ 앞뒤 쓰레기 제거(`diag::cheap_repair`, 외부 프로그램 없음) → ④ qpdf 복구 → ⑤ 실패하면 단계별 결과를 `detail`(여러 줄)에 담아 `CORRUPT`/`QPDF_BLOCKED`.
- `self_check()` → `{name, ok, detail}[]`: 앱 실행 파일 위치, pdfium 불러오기·내장 샘플 PDF 열기·그리기, qpdf 위치·실행, 임시 폴더, 데이터 폴더 쓰기. 보안 프로그램 허용 목록 등록에 쓸 경로가 첫 항목이다.

`self_check` 는 PDF 열기 점검 뒤에 이름이 `업데이트용 · `으로 시작하는 항목(GitHub DNS, 443 직접 연결, Windows 프록시 설정)을 덧붙인다. UI는 이 항목의 실패를 PDF 열기 경고와 따로 센다. `update_check`/`update_download` 의 NETWORK 오류 메시지는 원인 사슬(`A ← B ← C`)을 포함한다.

Python 보조 읽기(0.2.7): 직접 읽은 바이트가 PDF가 아니면 동봉 `python\\python.exe`와 `read_file.py`를 별도 프로세스로 실행해 내용을 다시 읽는다. 보안 제품이 해당 프로세스의 읽기를 허용하는 경우에만 열릴 수 있다. 원본 경로는 Python에 넘기며, Python은 파일 내용을 표준 출력으로 반환하고 원본을 변경하지 않는다. 성공하면 `warnings`에 Python 보조 읽기 안내가 붙고, 실패하면 `NOT_PDF` 진단에 이유가 추가된다.

호환 열기(0.2.6): `open_documents` 에서 PDF 엔진이 `CORRUPT` 로 못 열고 앞뒤 쓰레기 제거·qpdf 복구도 실패하면, 마지막으로 `pyfix::rewrite`(동봉 `python\python.exe -I pdf_rewrite.py <임시 입력> <임시 출력>`, 암호는 표준 입력)로 pypdf가 다시 쓴 PDF를 연다. 성공하면 `warnings` 에 "호환 열기(pypdf)" 안내가 붙고, 다시 쓴 문서는 암호가 풀린 상태로 다룬다. 실패하면 `CORRUPT` 의 `detail` 에 단계별 이유가 덧붙는다. 원본 경로는 Python에 넘기지 않는다. 개발·시험용 환경 변수 `MODUPDF_PYTHON`/`MODUPDF_PYREWRITE`. `self_check` 에 "호환 열기(pypdf)" 항목이 추가된다.

0.1.6: `app_info` 에 `exe`(실행 파일 경로)가 추가됐다. `self_check` 의 "업데이트용" 항목에 Windows가 알려 준 프록시와 `CONNECT github.com:443` 결과가 들어간다. 업데이트 확인·내려받기는 `netproxy::proxy_for_url`(WinHTTP: PAC·자동 감지·고정)로 얻은 프록시를 쓴다.

## 17. 0.2.0 추가 명령 (쪽 다루기·문서 관리·비교·일괄)
| 명령 | 인자 | 반환·설명 |
|---|---|---|
| `doc_info` | `docId` | `DocInfo{title,author,subject,keywords,creator,producer,creationDate,modDate}` 첫 원본의 문서 정보 |
| `title_file_name` | `docId` | `string?` 제목으로 만든 파일 이름(없으면 null) |
| `chapters` | `docId, level` | `Chapter[]{title,level,start}` 북마크를 화면에 보이는 쪽 위치로 |
| `pages_split_regions` | `docId, pageIds, cols, rows, rtl` | `{doc,newPageIds}` 쪽마다 cols x rows 구역으로 나눠 자르기 창만 달리한 쪽으로 대체(되돌리기 가능) |
| `resize_document` | `docId, pageIds?, spec{paper: a3\|a4\|a5\|b5\|letter\|legal\|scale, scalePct}, name` | `DocState` 새 문서(비율을 지켜 가운데 맞춤, 링크·주석은 가져가지 않음) |
| `image_scan` | `docId, pageIds?, minSide?` | `{count,unique,pagesWithImages}` |
| `extract_images` | `docId, pageIds?, dir, minSide?, format: png\|jpg` | `{files,duplicates,small}` 같은 그림은 한 번만 |
| `compare_documents` | `a, b` | `CompareReport{pagesA,pagesB,rows[{a,b,status,added,removed,pixel}],changed,same,addedPages,removedPages}` |
| `compare_detail` | `a, b, pageA?, pageB?` | `{textA,textB: {t,op: eq\|del\|ins}[], hasTextA, hasTextB, image(data URL), pixel}` |
| `batch_run` | `paths, dir, spec{options: SaveOptions, suffix, rotate?, nameFromTitle}, passwords?` | `BatchItem[]{path,output,ok,error,bytesIn,bytesOut,pages,warnings}` 파일마다 새 파일로 저장, 실패해도 계속. 진행은 `job-progress{job:"batch"}` |

`SaveOptions` 추가 필드: `info`(문서 정보; `stripHidden`과 함께 주면 무시), `stripAnnotations`, `permissions{allowPrint,allowCopy,allowEdit}`(권한 암호=`password.owner` 필요, `password.user`는 비워도 됨), `stamp{path,page,under,firstOnly}`(겹칠 PDF는 대화상자로 고른 파일만). `SplitSpec` 추가: `{kind:"chapters", level}`.

## Office·표 (0.2.8)
- `office_to_pdf({input, path})`, `doc_to_docx({docId, path})`, `doc_to_pptx({docId, path})`: Windows의 MS Office를 COM으로 호출. `pick_open_files`의 kind `office`, `pick_save_path`의 ext `docx|pptx|xlsx`.
- `table_image({docId, pageId})` → data URL(PNG, 회전 반영·자르기 없음). 표 좌표는 이 그림의 0~1.
- `table_extract({docId, pageIds, region, cols?})` → `[{cols, nRows, cells:[{r,c,rs,cs,text}], ruled}]`, `table_save({tables, path})`.
- `pages_deskew({docId, pageIds, angle?})` → `{doc, fixed, straight, skipped}`: angle(기운 정도, ±10°)이 없으면 쪽마다 자동. 바로잡은 쪽은 그림 쪽으로 바뀌고 오버레이가 있는 쪽은 건너뛴다.
