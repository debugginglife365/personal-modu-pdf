#!/usr/bin/env bash
# 사용법: tests/e2e/run.sh <가로x세로> <light|dark> <출력 폴더> <합성 PDF 폴더>
# 디버그 빌드를 가상 화면(xvfb)에서 띄우고 e2e.js를 실행한다. 사용자 데이터(보관함 등)는 출력 폴더 안으로 돌린다.
set -u
SIZE=${1:-1280x800}; THEME=${2:-light}; OUT=${3:?out}; FIX=${4:?fixtures}
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
TAG="${SIZE}_${THEME}"; RUN="$OUT/$TAG"; mkdir -p "$RUN/xdg"
{ echo "const CFG = { tag: '$TAG', theme: '$THEME', fix: '$FIX' };"; cat "$ROOT/tests/e2e/e2e.js"; } > "$RUN/script.js"
rm -f "$RUN/log.txt"
export GTK_IM_MODULE=gtk-im-context-simple XMODIFIERS= GDK_BACKEND=x11 WEBKIT_DISABLE_COMPOSITING_MODE=1 WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS=1
export MODUPDF_PDFIUM=${MODUPDF_PDFIUM:-$HOME/.cache/modupdf/pdfium/lib}
export XDG_DATA_HOME="$RUN/xdg" XDG_CONFIG_HOME="$RUN/xdg" XDG_CACHE_HOME="$RUN/xdg"
export MODUPDF_E2E_JS="$RUN/script.js" MODUPDF_E2E_DIR="$RUN" MODUPDF_E2E_SIZE="${SIZE}"
timeout 240 xvfb-run -a -s "-screen 0 ${SIZE}x24" "$ROOT/target/debug/modupdf" > "$RUN/app.out" 2>&1
echo "exit=$?"; cat "$RUN/log.txt" 2>/dev/null | tail -60
