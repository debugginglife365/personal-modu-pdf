# 모두의 PDF (Android)

PC판 엔진(`crates/engine`)을 flutter_rust_bridge 로 함께 쓰는 휴대폰판. 기획·시안은 `docs/mobile/`.

## 지금 되는 것

- PDF 열기(파일 고르기, 다른 앱의 "열기"·"공유"), 최근 문서, 암호 문서
- 쪽 보기와 두 손가락 확대, 검색(찾은 줄로 이동·형광 표시), 목차
- 공유, 밝게·어둡게

아직 없는 것: 서명·글자, 마스킹·보안, 쪽 정리, 합치기·스캔·OCR, 앱 아이콘, 업데이트 확인.

## 빌드

`tools/fetch-android-deps.sh` 로 PDFium·qpdf 를 받은 뒤(처음부터 끝까지 돌려 본 적은 없음):

    flutter build apk --release --target-platform android-arm64

`rust/src/api` 를 고치면 `flutter_rust_bridge_codegen generate` 를 다시 돌린다.
