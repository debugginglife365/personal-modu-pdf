#!/usr/bin/env bash
# 빌드에 필요한 외부 바이너리를 받아 resources/ 아래에 둔다(Git에는 올리지 않음).
# 사용법: tools/fetch-deps.sh [linux|win]
set -euo pipefail
cd "$(dirname "$0")/.."
OS="${1:-linux}"
PDFIUM_TAG="${PDFIUM_TAG:-chromium/8206}"
mkdir -p resources/pdfium resources/qpdf resources/licenses
tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT
case "$OS" in
  linux) asset="pdfium-linux-x64.tgz" ;;
  win)   asset="pdfium-win-x64.tgz" ;;
  *) echo "usage: $0 [linux|win]" >&2; exit 2 ;;
esac
curl -fsSL "https://github.com/bblanchon/pdfium-binaries/releases/download/${PDFIUM_TAG}/${asset}" -o "$tmp/pdfium.tgz"
tar -xzf "$tmp/pdfium.tgz" -C "$tmp"
if [ "$OS" = win ]; then cp "$tmp/bin/pdfium.dll" resources/pdfium/; else cp "$tmp/lib/libpdfium.so" resources/pdfium/; fi
cp -r "$tmp/licenses/." resources/licenses/ 2>/dev/null || true
if [ "$OS" = win ]; then
  QPDF_VER="${QPDF_VER:-12.3.2}"
  curl -fsSL "https://github.com/qpdf/qpdf/releases/download/v${QPDF_VER}/qpdf-${QPDF_VER}-msvc64.zip" -o "$tmp/qpdf.zip"
  unzip -q -o "$tmp/qpdf.zip" -d "$tmp/qpdf"
  cp -r "$tmp"/qpdf/qpdf-*/. resources/qpdf/
fi
echo "ok: resources/ 준비됨 ($OS)"
