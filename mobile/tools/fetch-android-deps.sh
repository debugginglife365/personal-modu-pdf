#!/usr/bin/env bash
# 안드로이드 빌드에 필요한 PDFium·qpdf·언어 파일을 준비한다(Git에는 올리지 않음).
set -euo pipefail
M=$(cd "$(dirname "$0")/.." && pwd)
W=$(mktemp -d); trap 'rm -rf "$W"' EXIT
mkdir -p "$W/q" "$W/j" "$M/assets/tessdata"
curl -fsSL https://github.com/qpdf/qpdf/releases/download/v12.3.2/qpdf-12.3.2.tar.gz | tar -xz -C "$W/q"
curl -fsSL https://github.com/libjpeg-turbo/libjpeg-turbo/releases/download/3.1.0/libjpeg-turbo-3.1.0.tar.gz | tar -xz -C "$W/j"
STRIP=$HOME/Android/Sdk/ndk/28.2.13676358/toolchains/llvm/prebuilt/linux-x86_64/bin/llvm-strip
for pair in "arm64 arm64-v8a" "x64 x86_64"; do
  set -- $pair
  d="$M/android/app/src/main/jniLibs/$2"; mkdir -p "$d" "$W/p-$1"
  curl -fsSL "https://github.com/bblanchon/pdfium-binaries/releases/download/chromium/8206/pdfium-android-$1.tgz" | tar -xz -C "$W/p-$1"
  cp "$W/p-$1/lib/libpdfium.so" "$d/"
  "$M/tools/build-qpdf.sh" "$2" "$W" "$W/build"
  "$STRIP" -o "$d/libqpdf_exec.so" "$W/build/q-$2/qpdf/qpdf"
done
for l in kor eng; do
  curl -fsSL -o "$M/assets/tessdata/$l.traineddata" "https://github.com/tesseract-ocr/tessdata_fast/raw/main/$l.traineddata"
done
