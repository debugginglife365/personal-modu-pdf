#!/usr/bin/env bash
# Android 판 릴리스: tools/release.sh 릴리스노트.md
set -euo pipefail
notes=$(realpath "$1")
cd "$(dirname "$0")/.."
ver=$(sed -n 's/^version: \([0-9.]*\)+.*/\1/p' pubspec.yaml)
export PATH="$HOME/Android/flutter/bin:$HOME/.cargo/bin:$PATH"
buildq run --name "modupdf mobile $ver apk" --kind android -- env PATH="$PATH" flutter build apk --release --target-platform android-arm64
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
cp build/app/outputs/flutter-apk/app-release.apk "$tmp/modupdf-mobile-$ver.apk"
echo "$ver" > "$tmp/version.txt"
gh release create "mobile-v$ver" "$tmp/modupdf-mobile-$ver.apk" --target mobile --title "[Android] 모두의 PDF $ver" --notes-file "$notes" --latest=false
# APK 가 올라간 뒤에 버전 파일을 바꾼다. 앱은 이 파일만 본다.
if ! gh release view android-update >/dev/null 2>&1; then
  gh release create android-update --target mobile --title "[Android] 업데이트 확인용" \
    --notes "Android 앱이 새 버전을 확인하는 파일입니다. 설치 파일은 [Android] 릴리스에서 받으세요." --prerelease --latest=false
fi
gh release upload android-update "$tmp/version.txt" --clobber
