#!/usr/bin/env bash
# Homebrew의 qpdf와 딸린 라이브러리를 resources/qpdf 에 담아 앱 안에서만 돌게 한다. (brew install qpdf 필요)
set -euo pipefail
cd "$(dirname "$0")/.."
B=/opt/homebrew/opt
out=resources/qpdf
rm -rf "$out" && mkdir -p "$out/bin" "$out/lib" resources/licenses
cp "$B/qpdf/bin/qpdf" "$out/bin/"
cp -L "$B/qpdf/lib/libqpdf.30.dylib" "$B/jpeg-turbo/lib/libjpeg.8.dylib" "$B"/openssl@4/lib/libcrypto.4.dylib "$out/lib/"
chmod u+w "$out"/bin/* "$out"/lib/*
for f in "$out"/bin/qpdf "$out"/lib/*.dylib; do
  for dep in $(otool -L "$f" | awk 'NR>1 && /homebrew|@rpath/{print $1}'); do
    install_name_tool -change "$dep" "@loader_path/$([[ $f == */bin/* ]] && echo ../lib/)$(basename "$dep")" "$f"
  done
  [[ $f == *.dylib ]] && install_name_tool -id "@loader_path/$(basename "$f")" "$f"
done
codesign --force -s - "$out"/lib/*.dylib "$out"/bin/qpdf
for p in qpdf jpeg-turbo openssl@4; do
  for l in LICENSE.txt LICENSE.md LICENSE NOTICE.md; do
    [ -f "$B/$p/$l" ] && cp "$B/$p/$l" "resources/licenses/$p-$l"
  done
done
! otool -L "$out"/bin/qpdf "$out"/lib/*.dylib | grep -q /opt/homebrew
env -i "$out/bin/qpdf" --version | head -1
