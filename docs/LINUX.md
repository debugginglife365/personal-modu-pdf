# 모두의 PDF Linux판

Ubuntu 24.04 이상(64비트 PC)에서 씁니다. 문서는 내 PC 안에서만 처리합니다.

## 설치
[릴리스 목록](https://github.com/debugginglife365/personal-modu-pdf/releases?q=Linux&expanded=true)에서 `[Linux]`로 시작하는 항목의 `.deb`를 받아, 받은 폴더에서 실행합니다.

```bash
sudo apt install ./ModuPDF-linux-0.2.14_amd64.deb
```

`apt`가 필요한 구성요소(Tesseract 한국어·영어, 나눔글꼴, python3 등)와 권장 구성요소(LibreOffice, GNOME Keyring)를 함께 설치합니다.
삭제는 `sudo apt remove modu-pdf` 입니다.

## 업데이트
앱 위쪽의 "업데이트" 버튼을 누르면 내려받아 설치합니다. 설치할 때 관리자 암호를 묻습니다. 설치 파일은 서명을 확인합니다.
Linux판은 자기 채널(`linux-update`)만 보며 Windows판의 업데이트에는 영향이 없습니다.

## Windows판과 다른 점
| 기능 | Windows | Linux |
|---|---|---|
| 내장 OCR | Windows OCR | Tesseract(한국어+영어). 인식 결과가 Windows와 다를 수 있음 |
| 서명·도장 보관함 | DPAPI(Windows 계정) | 열쇠는 로그인 키링, 파일은 AES-256-GCM. 키링이 없으면 저장하지 않고 이번 한 번만 넣기 |
| Word·PowerPoint → PDF, PDF → Word | 설치된 MS Office | LibreOffice. 글꼴·배치가 MS Office와 다를 수 있음 |
| PDF → PowerPoint | MS PowerPoint | 앱이 직접 만듦(쪽마다 그림 한 장) |
| 다른 창으로 쪽 복사·붙여넣기 | Windows 클립보드 | 시스템 클립보드. 다른 것을 복사하면 쪽은 붙지 않음. 복사한 창을 닫으면 다른 창에 붙여 넣지 못할 수 있음 |
| 모두의 캡쳐에서 바로 받기 | 지원 | 없음. 캡처한 그림은 Ctrl+V로 붙이기 |
| 호환 열기(pypdf) | 동봉 Python | 시스템의 python3 + 동봉 pypdf(같은 버전) |
| Python 보조 읽기 | 지원 | 없음 |
| 회사 프록시 자동 감지(PAC) | 지원 | 없음. `HTTPS_PROXY` 환경 변수를 따름 |

## 빌드
Docker가 있으면 `tools/local-release-linux.sh`가 Ubuntu 24.04 컨테이너에서 시험과 `.deb` 빌드를 합니다.

## 0.2.14
- Linux 첫 공개판(Ubuntu 24.04 이상). Windows판 0.2.14와 같은 기능이며, 다른 점은 설명서(docs/LINUX.md)에 있습니다.
