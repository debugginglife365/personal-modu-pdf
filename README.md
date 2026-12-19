# 모두의 PDF (ModuPDF)

Windows용 PDF 도구. **모든 처리는 내 PC 안에서만** 합니다. 무료, MIT 라이선스.

보기, 합치기, 나누기(범위·크기·목차별), 용지·배율 바꾸기, 구역 나누기, 두 문서 비교, 일괄 처리, 문서 정보·권한 편집, 이미지 꺼내기, 회전/삭제/순서 바꾸기, 자르기, 여러 쪽 모아찍기, 빈 쪽 찾기, **마스킹(개인정보 가리기)**, 서명·도장·글자·체크·형광펜, 이미지 변환, 텍스트 추출, 암호 설정/해제, 숨은 정보 제거, 워터마크, 쪽 번호, 압축, 스캔 보정, 검색, 목차, 인쇄, OCR, 버튼 한 번 업데이트.

## 개인정보 원칙
- 문서·서명·파일 이름을 어디에도 보내지 않습니다. 네트워크는 (1) GitHub Releases 업데이트 확인·내려받기 (2) 사용자가 경고를 확인하고 고른 외부 OCR 두 곳뿐입니다. 화면(WebView)의 CSP가 그 밖의 외부 연결을 막습니다.
- 서명·도장은 `%LOCALAPPDATA%\ModuPDF\vault`에 Windows DPAPI(현재 사용자 범위)로 암호화해 저장합니다. 내보내기·동기화 기능이 없고 하나 또는 전체 삭제가 됩니다.
- 마스킹 저장은 "안전 저장"입니다. 쪽 전체를 그림으로 바꿔 글자 정보를 없앤 새 PDF로 저장하고, 저장 뒤 글자가 0인지 다시 검사합니다. 원본 파일은 덮어쓰지 않습니다.
- OCR의 Claude API 키는 메모리에만 두고 저장하지 않습니다. 외부 OCR은 요금과 중요 정보 유출 가능성을 경고하고 확인한 뒤에만 실행합니다.

## 구성
- `crates/engine`: 순수 Rust 엔진 (PDFium 동적 로딩, qpdf)
- `src-tauri`: Tauri 2 명령 어댑터, 업데이트
- `ui/`: 화면 (정적 파일, ES 모듈·일반 CSS·시스템 글꼴. 외부 CDN 없음)
- `tests/ui`: 화면 자동 시험(Playwright + 가짜 엔진). `tests/e2e`: 실제 앱(디버그 빌드) 화면 점검
- `docs/API.md`: 화면이 부르는 명령 규격

## 개발 (Linux)
```bash
tools/fetch-deps.sh linux          # resources/pdfium 에 libpdfium.so
export MODUPDF_PDFIUM=$PWD/resources/pdfium
cargo test -p modupdf-engine
cargo build -p modupdf
```
qpdf가 PATH에 없으면 관련 시험은 건너뜁니다. 일부 샌드박스에서 qpdf는 `.pdf` 확장자 파일만 읽을 수 있어, 임시 파일 이름을 `.tmp.pdf`로 끝내고 있습니다.

## 시험
```bash
# 엔진
cargo test -p modupdf-engine
# 화면 (Playwright가 설치된 node_modules 경로를 NODE_PATH로 지정)
NODE_PATH=<node_modules> node tests/ui/run.cjs [이름 일부]
# 실제 앱 화면 점검(xvfb 필요). 합성 PDF 만들기 -> 실행
cargo run -p modupdf-engine --example make_fixtures -- /tmp/fx
cargo build -p modupdf && tests/e2e/run.sh 1280x800 light /tmp/e2e /tmp/fx
```
화면 시험은 `ui/`를 앱과 같은 CSP로 서빙하고 `window.__TAURI__`를 가짜 엔진으로 바꿔 실제 마우스·키보드 입력으로 확인합니다(외부 네트워크 없음). 시험용 PDF와 캡처는 저장소에 넣지 않습니다.

## 빌드 (Windows)
```powershell
bash tools/fetch-deps.sh win
$env:MODUPDF_RELEASE_REPO = "owner/repo"
$env:TAURI_SIGNING_PRIVATE_KEY_PATH = "<업데이트 서명 비공개 키 경로>"
cargo tauri build
```
설치 파일은 `ModuPDF-setup-<버전>.exe`(NSIS, 현재 사용자 설치)로 만들고, 릴리스에 설치 파일과 `latest.json`(및 `.sig`)을 올립니다. 비공개 키는 저장소에 넣지 않습니다.

## 라이선스
MIT. 외부 구성요소는 `THIRD_PARTY_NOTICES.txt` 참고.
