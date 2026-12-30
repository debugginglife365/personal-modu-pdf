#!/usr/bin/env bash
# 빌드에 필요한 외부 바이너리를 받아 resources/ 아래에 둔다(Git에는 올리지 않음).
# 사용법: tools/fetch-deps.sh [linux|win]
set -euo pipefail
cd "$(dirname "$0")/.."
OS="${1:-linux}"
PDFIUM_TAG="${PDFIUM_TAG:-chromium/8206}"
mkdir -p resources/pdfium resources/qpdf resources/licenses
tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT
PYPDF_VER="6.21.2"
PYPDF_URL="https://files.pythonhosted.org/packages/1b/4d/c9d2d67f204eff463237a1a8f5e25a6923b7b1043982b91fcaf104c8ef60/pypdf-${PYPDF_VER}-py3-none-any.whl"
PYPDF_SHA256="1d44d1a3a200f25062adff0085b02040e4646431ac2ccac22e42679e91466084"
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
  # 호환 열기(pypdf): 공식 Python embeddable 배포판 + pypdf 휠(순수 Python, 3.11 이상은 추가 의존성 없음).
  # 스캐너·복합기 PDF를 PDFium·qpdf가 못 열 때 pypdf로 다시 쓴다(crates/engine/src/pyfix.rs).
  PY_VER="${PY_VER:-3.12.7}"
  curl -fsSL "https://www.python.org/ftp/python/${PY_VER}/python-${PY_VER}-embed-amd64.zip" -o "$tmp/python.zip"
  curl -fsSL "$PYPDF_URL" -o "$tmp/pypdf.whl"
  echo "$PYPDF_SHA256  $tmp/pypdf.whl" | sha256sum -c - >/dev/null
  rm -rf resources/python && mkdir -p resources/python
  unzip -q -o "$tmp/python.zip" -d resources/python
  unzip -q -o "$tmp/pypdf.whl" 'pypdf/*' -d resources/python   # ._pth의 "."(python.exe 폴더)에서 import된다
  cp tools/pyembed/pdf_rewrite.py resources/python/pdf_rewrite.py
  cp tools/pyembed/read_file.py resources/python/read_file.py
  mkdir -p resources/licenses
  unzip -p "$tmp/pypdf.whl" "pypdf-${PYPDF_VER}.dist-info/licenses/LICENSE" > resources/licenses/pypdf-LICENSE 2>/dev/null \
    || unzip -p "$tmp/pypdf.whl" "pypdf-${PYPDF_VER}.dist-info/LICENSE" > resources/licenses/pypdf-LICENSE 2>/dev/null || true
fi
if [ "$OS" = linux ]; then
  # Ubuntu 24.04의 python3-pypdf는 오래돼 일부 손상 PDF를 못 연다. Windows판과 같은 버전을 동봉한다
  rm -rf resources/python && mkdir -p resources/python
  curl -fsSL "$PYPDF_URL" -o "$tmp/pypdf.whl"
  echo "$PYPDF_SHA256  $tmp/pypdf.whl" | sha256sum -c - >/dev/null
  unzip -q -o "$tmp/pypdf.whl" 'pypdf/*' -d resources/python
  cp tools/pyembed/pdf_rewrite.py resources/python/pdf_rewrite.py
  unzip -p "$tmp/pypdf.whl" "pypdf-${PYPDF_VER}.dist-info/licenses/LICENSE" > resources/licenses/pypdf-LICENSE
  # Ubuntu 24.04의 qpdf 11은 끝이 잘린 PDF를 복구하지 못한다. 공식 배포판(Windows판과 같은 12.3.2)을 동봉한다
  curl -fsSL "https://github.com/qpdf/qpdf/releases/download/v12.3.2/qpdf-12.3.2-bin-linux-x86_64.zip" -o "$tmp/qpdf.zip"
  echo "44f2c53bf784c0143128d80d2b9946e9793962c5bb403b75c0024cb4d8e346b9  $tmp/qpdf.zip" | sha256sum -c - >/dev/null
  unzip -q "$tmp/qpdf.zip" -d "$tmp/qpdf"
  rm -rf resources/qpdf && mkdir -p resources/qpdf/bin resources/qpdf/lib
  cp "$tmp/qpdf/bin/qpdf" resources/qpdf/bin/
  # 심볼릭 링크는 실제 파일로 복사하고, 링크가 가리키던 긴 이름은 넣지 않는다
  for f in "$tmp"/qpdf/lib/*; do case "$f" in *.so.*.*) ;; *) cp -L "$f" resources/qpdf/lib/ ;; esac; done
fi
echo "ok: resources/ 준비됨 ($OS)"
