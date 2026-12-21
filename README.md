# 모두의 PDF (ModuPDF)

Windows용 PDF 도구. **모든 처리는 내 PC 안에서만** 합니다. 무료, MIT 라이선스.

보기, 합치기, 나누기(범위·크기·목차별), 용지·배율 바꾸기, 구역 나누기, 두 문서 비교, 일괄 처리, 문서 정보·권한 편집, 이미지 꺼내기, 회전/삭제/순서 바꾸기, 자르기, 여러 쪽 모아찍기, 빈 쪽 찾기, **마스킹(개인정보 가리기)**, 서명·도장·글자·체크·형광펜, 이미지 변환, 텍스트 추출, 암호 설정/해제, 숨은 정보 제거, 워터마크, 쪽 번호, 압축, 스캔 보정, 검색, 목차, 인쇄, OCR, 버튼 한 번 업데이트.

## 개인정보 원칙
- 문서·서명·파일 이름을 어디에도 보내지 않습니다. 네트워크는 (1) GitHub Releases 업데이트 확인·내려받기 (2) 사용자가 경고를 확인하고 고른 외부 OCR 두 곳뿐입니다. 화면(WebView)의 CSP가 그 밖의 외부 연결을 막습니다.
- 서명·도장은 `%LOCALAPPDATA%\ModuPDF\vault`에 Windows DPAPI(현재 사용자 범위)로 암호화해 저장합니다. 내보내기·동기화 기능이 없고 하나 또는 전체 삭제가 됩니다.
- 마스킹 저장은 "안전 저장"입니다. 쪽 전체를 그림으로 바꿔 글자 정보를 없앤 새 PDF로 저장하고, 저장 뒤 글자가 0인지 다시 검사합니다. 원본 파일은 덮어쓰지 않습니다.
- OCR의 Claude API 키는 메모리에만 두고 저장하지 않습니다. 외부 OCR은 요금과 중요 정보 유출 가능성을 경고하고 확인한 뒤에만 실행합니다.

## 손상·호환성 문제가 있는 PDF 열기
PDF 엔진(PDFium)이 못 열면 아래 순서로 다시 시도하고, 끝까지 안 되면 각 단계의 실패 이유를 "진단 복사"로 보여 줍니다.
1. 앞뒤에 붙은 쓰레기 데이터 제거(외부 프로그램 없음)
2. qpdf로 구조 복구
3. **호환 열기(pypdf)**: 동봉한 Python의 pypdf로 읽어 새 PDF로 다시 쓴 뒤 엽니다.

**왜 pypdf(Python)를 하위 프로세스로 부르나.** 일부 스캐너·복합기가 만든 PDF는 용량이 아니라 파서 호환성 문제로 엄격한 파서가 열지 못합니다. 같은 문제를 겪은 다른 사내 PDF 분할 도구에서 .NET의 PdfSharp와 PdfPig(관대한 파싱 옵션 포함)를 모두 시도했지만 회사에서 실제로 쓰는 일부 스캐너·복합기 PDF를 열지 못했고, 같은 파일을 회사에서는 이미 pypdf로 문제없이 처리해 왔습니다. 그래서 새 라이브러리를 찾아 헤매는 대신 검증된 pypdf를 그대로 재사용합니다(`crates/engine/src/pyfix.rs`가 `python\pdf_rewrite.py`를 하위 프로세스로 호출). 반대로 PDF를 새로 만드는 쪽(저장·합치기 등)은 앱이 직접 만드는 파일이라 파싱 위험이 없으므로 PDFium·qpdf를 그대로 씁니다.
- Python에는 앱이 읽은 내용의 임시 사본만 넘깁니다. 원본 파일 경로는 넘기지 않고, 원본을 바꾸지 않습니다. 암호는 명령줄이 아니라 표준 입력으로 넘깁니다.
- `python.exe -I`로 실행해 사용자 환경 변수·사용자 패키지를 무시하고 동봉된 pypdf만 씁니다.
- 동봉: 공식 Python embeddable 배포판 + pypdf 휠(버전·SHA-256 고정, `tools/fetch-deps.sh`). 설정의 "환경 점검"에 "호환 열기(pypdf)" 줄이 나옵니다.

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
# 호환 열기 시험은 Python+pypdf가 있을 때만 돈다(없으면 건너뜀)
MODUPDF_PYTHON=<pypdf가 설치된 python> MODUPDF_PYREWRITE=$PWD/tools/pyembed/pdf_rewrite.py cargo test -p modupdf-engine --test pyfix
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

## 판(edition): 표준판과 가벼운판
같은 소스로 두 가지 설치 파일을 만들 수 있습니다. 기능 차이는 호환 열기(pypdf) 하나뿐입니다.

| 판 | 설치 파일 | 업데이트 파일 | 내용 |
|---|---|---|---|
| 표준판 | `ModuPDF-setup-<버전>.exe` | `latest.json` | Python embeddable + pypdf 포함(약 24MB 추가) |
| 가벼운판 | `ModuPDF-lite-setup-<버전>.exe` | `latest-lite.json` | Python·pypdf 없음. 보안 프로그램이 동봉 python.exe를 문제 삼는 PC용 |

- 판은 빌드 때 `MODUPDF_EDITION=lite`로 정해지고, 앱은 자기 판의 업데이트 파일만 봅니다. 그래서 **한 번 설치한 판으로만 계속 업데이트**되고, 판을 바꾸려면 릴리스 목록에서 다른 판 설치 파일을 한 번 직접 설치합니다(설치 훅이 이전 `python` 폴더를 지웁니다).
- 설정의 "현재 버전" 옆과 진단 복사 결과에 판이 표시됩니다.
- 0.2.6까지 설치된 앱은 모두 표준판(`latest.json`)으로 업데이트됩니다.

```bash
tools/local-release.sh v0.2.7 --publish                        # 표준판: 릴리스를 만들고 올린다
MODUPDF_EDITION=lite tools/local-release.sh v0.2.7 --publish   # 가벼운판: 같은 릴리스에 파일을 덧붙인다
```
가벼운판을 올리기 시작했다면 매 릴리스마다 두 판을 모두 올려야 합니다. 한쪽만 올리면 다른 판 사용자는 `releases/latest`에서 업데이트 파일을 찾지 못해 업데이트 확인이 실패합니다.

## 라이선스
MIT. 외부 구성요소는 `THIRD_PARTY_NOTICES.txt` 참고.
