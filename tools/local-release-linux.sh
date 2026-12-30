#!/usr/bin/env bash
# Linux(.deb) 로컬 빌드·배포 (Docker, Ubuntu 24.04).
#   tools/local-release-linux.sh            작업 폴더를 빌드·시험해 ~/tmp/modu-pdf-local/linux-v<버전>/ 에 둔다
#   tools/local-release-linux.sh --publish  커밋·태그(linux-v<버전>)된 상태를 빌드해 GitHub에 올린다
# Windows판의 releases/latest 는 건드리지 않는다(--latest=false). Linux 앱은 linux-update 릴리스의 latest-linux.json 만 본다.
set -euo pipefail
export PATH="$HOME/.cargo/bin:$PATH"   # buildq 환경에는 cargo가 없을 수 있다
PUBLISH=${1:-}
REPO=$(cd "$(dirname "$0")/.." && pwd)
VER=$(sed -n 's/^version = "\(.*\)"/\1/p' "$REPO/Cargo.toml" | head -1)
TAG=linux-v$VER
GHREPO=${MODUPDF_RELEASE_REPO:-debugginglife365/personal-modu-pdf}
KEY=$HOME/.config/modu-pdf/updater.key
OUT=$HOME/tmp/modu-pdf-local/$TAG
CACHE=$HOME/.cache/modupdf-linux-build
DEB=ModuPDF-linux-${VER}_amd64.deb
die(){ echo "$*" >&2; exit 1; }
if [ "$PUBLISH" = --publish ]; then
  [ -s "$KEY" ] || die "업데이트 서명 키가 없습니다"
  [ -z "$(git -C "$REPO" status --porcelain)" ] || die "커밋하지 않은 변경이 있습니다"
  [ "$(git -C "$REPO" rev-parse "$TAG^{commit}")" = "$(git -C "$REPO" rev-parse HEAD)" ] || die "태그 $TAG 가 HEAD가 아닙니다"
  ! gh release view "$TAG" --repo "$GHREPO" >/dev/null 2>&1 || die "이미 릴리스가 있습니다: $TAG"
fi
mkdir -p "$OUT" "$CACHE"
# 이전 빌드의 결과가 릴리스에 섞이지 않게 먼저 지운다
rm -f "$OUT"/*.deb "$OUT"/*.sig "$OUT"/SHA256SUMS "$OUT"/latest-linux.json
( cd "$REPO" && tools/fetch-deps.sh linux )
docker build -q -t modupdf-linux-builder - < "$REPO/tools/linux-builder.Dockerfile" >/dev/null
docker run --rm --name modupdf-linux-build --user "$(id -u):$(id -g)" -e MODUPDF_RELEASE_REPO="$GHREPO" \
  -v "$REPO:/src" -v "$CACHE:/cache" -v "$OUT:/out" modupdf-linux-builder bash /src/tools/linux-build.sh
mv -f "$OUT/ModuPDF_${VER}_amd64.deb" "$OUT/$DEB"
(cd "$OUT" && sha256sum "$DEB" > SHA256SUMS)
ls -l "$OUT"
[ "$PUBLISH" = --publish ] || exit 0

# 서명은 컨테이너 밖에서 한다(비밀키를 빌드 환경에 넣지 않는다)
TAURI_SIGNING_PRIVATE_KEY_PASSWORD="" cargo tauri signer sign -f "$KEY" "$OUT/$DEB" >/dev/null
python3 "$REPO/tools/verify-update-sig.py" "$OUT/$DEB" "$OUT/$DEB.sig" "$REPO/src-tauri/tauri.conf.json"
N=$(awk -v h="## $VER" 'index($0,h)==1{f=1;next} /^## /{f=0} f' "$REPO/docs/LINUX.md")
python3 - "$OUT" "$VER" "$GHREPO" "$TAG" "$DEB" "$N" <<'PY'
import json,sys,datetime
out,ver,repo,tag,deb,notes=sys.argv[1:7]
p={"signature":open(f"{out}/{deb}.sig").read(),"url":f"https://github.com/{repo}/releases/download/{tag}/{deb}"}
json.dump({"version":ver,"notes":notes.strip(),"pub_date":datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
 "platforms":{"linux-x86_64":p,"linux-x86_64-deb":p}},open(out+"/latest-linux.json","w"),ensure_ascii=False,indent=2)
PY
printf '%s\n' "$N" > "$OUT/notes.md"
gh release create "$TAG" "$OUT/$DEB" "$OUT/$DEB.sig" "$OUT/SHA256SUMS" --repo "$GHREPO" --verify-tag --latest=false \
  --title "[Linux] 모두의 PDF $VER" --notes-file "$OUT/notes.md"
gh release view linux-update --repo "$GHREPO" >/dev/null 2>&1 || gh release create linux-update --repo "$GHREPO" --target linux --prerelease --latest=false \
  --title "[Linux] 업데이트 확인용" --notes "Linux판 앱이 새 버전을 확인하는 파일입니다. 내려받기는 [Linux] 모두의 PDF 릴리스를 쓰세요."
gh release upload linux-update "$OUT/latest-linux.json" --clobber --repo "$GHREPO"
