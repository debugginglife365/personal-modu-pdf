# 모두의 PDF (Android)

PC판 엔진(`crates/engine`)을 flutter_rust_bridge 로 함께 쓰는 휴대폰판. 기획·시안은 `docs/mobile/`.

## 기능

- 열기(파일 고르기, 다른 앱의 "열기"·"공유"), 최근 문서, 암호 문서, 검색·목차, 공유
- 서명(그리기·사진)·도장·글자·체크
- 개인정보 자동 찾기·단어·손으로 가리기 후 안전 저장, 암호 설정·해제(이 문서에 적용 또는 새 파일), 숨은 정보 제거
- 쪽 순서·회전·삭제·고른 쪽 저장, 합치기(PDF·사진), 카메라 스캔(Google Play 서비스), 압축
- OCR: 휴대폰에서(PP-OCRv5). 문서가 휴대폰 밖으로 나가지 않음
- 서버 정밀 OCR(PaddleOCR-VL, `server/ocr/`)은 배포판에서 꺼져 있음. `--dart-define=SERVER_OCR=true` 로 빌드하면 초대 코드 방식으로 켜짐
- 새 버전 확인(릴리스 `android-update` 의 `version.txt`)

## 빌드

`tools/fetch-android-deps.sh` 로 PDFium·qpdf·OCR 모델을 받은 뒤(처음부터 끝까지 돌려 본 적은 없음):

    flutter build apk --release --target-platform android-arm64

서명 정보는 `~/.config/modupdf-mobile/signing.properties`(저장소 밖). 없으면 debug 키.
`rust/src/api` 를 고치면 `flutter_rust_bridge_codegen generate` 를 다시 돌린다.

## 릴리스

`pubspec.yaml` 의 버전을 올리고 push 한 뒤:

    tools/release.sh 릴리스노트.md

APK 빌드, `mobile-vX.Y.Z` 릴리스, `android-update` 의 `version.txt` 갱신까지 한다.
PC판 업데이트가 `releases/latest` 를 읽으므로 휴대폰판 릴리스는 **latest 로 표시하지 않는다**.
