#!/usr/bin/env bash
# 빌드 컨테이너 안에서 도는 시험과 빌드. tools/local-release-linux.sh 가 부른다.
set -euo pipefail
cd /src
# 시험이 쓰는 설정·캐시·키링은 작업 전용 XDG 경로에 둔다(HOME은 바꾸지 않는다)
W=/tmp/work
export XDG_CONFIG_HOME=$W/config XDG_CACHE_HOME=$W/cache XDG_DATA_HOME=$W/data XDG_STATE_HOME=$W/state XDG_RUNTIME_DIR=$W/run
export CARGO_HOME=/cache/cargo CARGO_TARGET_DIR=/cache/target
mkdir -p "$XDG_CONFIG_HOME" "$XDG_CACHE_HOME" "$XDG_DATA_HOME" "$XDG_STATE_HOME" "$XDG_RUNTIME_DIR" "$CARGO_HOME"; chmod 700 "$XDG_RUNTIME_DIR"
export MODUPDF_PDFIUM=$PWD/resources/pdfium MODUPDF_RELEASE_REPO=${MODUPDF_RELEASE_REPO:-debugginglife365/personal-modu-pdf}
export MODUPDF_QPDF=$PWD/resources/qpdf/bin/qpdf
export MODUPDF_PYTHON=/usr/bin/python3 MODUPDF_PYREWRITE=$PWD/resources/python/pdf_rewrite.py MODUPDF_TEST_LINUX=1
echo "==== 시험"
# 시험용 임시 키링(이 컨테이너 안에서만 존재). 빈 암호가 아닌 고정 시험 암호로 잠금을 푼다
dbus-run-session -- bash -c 'echo -n test | gnome-keyring-daemon --unlock --components=secrets >/dev/null && cargo test --release -p modupdf-engine -p modupdf -- --test-threads=4'
echo "==== 빌드"
rm -rf "$CARGO_TARGET_DIR/release/bundle"
(cd src-tauri && cargo tauri build)
mkdir -p /out && cp "$CARGO_TARGET_DIR"/release/bundle/deb/*.deb /out/
echo "BUILD-OK"
