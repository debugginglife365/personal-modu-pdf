#!/usr/bin/env bash
# 빌드에 필요한 외부 바이너리를 받아 resources/ 아래에 둔다(Git에는 올리지 않음).
# 사용법: tools/fetch-deps.sh [linux|win]
set -euo pipefail
cd "$(dirname "$0")/.."
OS="${1:-linux}"
PDFIUM_TAG="${PDFIUM_TAG:-chromium/8206}"
mkdir -p resources/pdfium resources/qpdf resources/python resources/licenses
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
if [ "$OS" = win ]; then
  # 호환 읽기용 공식 Python embeddable 배포판(문서 보안(DRM)이 허용한 python.exe로 파일을 읽는 보조 수단). pip 패키지는 넣지 않는다.
  PY_VER="${PY_VER:-3.12.7}"
  curl -fsSL "https://www.python.org/ftp/python/${PY_VER}/python-${PY_VER}-embed-amd64.zip" -o "$tmp/python.zip"
  rm -rf resources/python && mkdir -p resources/python
  unzip -q -o "$tmp/python.zip" -d resources/python
  cp tools/pyembed/read_file.py resources/python/read_file.py
fi
echo "ok: resources/ 준비됨 ($OS)"
