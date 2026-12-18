#!/usr/bin/env bash
# 로컬 빌드·배포. Windows 빌드 VM(winvm bstart)에서 설치 파일을 만들고 GitHub 릴리스로 올린다.
#   tools/local-release.sh v0.1.0            빌드까지 하고 결과를 ~/tmp/modu-pdf-local/<태그>/ 에 둔다
#   tools/local-release.sh v0.1.0 --publish  빌드 뒤 GitHub 릴리스까지 올린다
set -euo pipefail
TAG=${1:?태그(예: v0.1.0)}; PUBLISH=${2:-}; VER=${TAG#v}
REPO=$(cd "$(dirname "$0")/.." && pwd); WINVM=$HOME/projects/personal/windows-vm/winvm
KEY=$HOME/.config/modu-pdf/updater.key; OUT=$HOME/tmp/modu-pdf-local/$TAG
GHREPO=${MODUPDF_RELEASE_REPO:-debugginglife365/personal-modu-pdf}
SSHOPT=(-i "$HOME/.ssh/id_winvm" -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR -P 22022)
die(){ echo "$*" >&2; exit 1; }
[ -s "$KEY" ] || die "업데이트 서명 키가 없습니다: $KEY"
git -C "$REPO" rev-parse -q --verify "refs/tags/$TAG" >/dev/null || die "태그가 없습니다: $TAG"
[ "$PUBLISH" != --publish ] || ! gh release view "$TAG" --repo "$GHREPO" >/dev/null 2>&1 || die "이미 릴리스가 있습니다: $TAG"

WAS=0; ST=$("$WINVM" status || true); case "$ST" in *"실행 중"*) WAS=1;; esac
if [ $WAS = 0 ]; then WINVM_MEM=${WINVM_MEM:-6G} WINVM_CPUS=${WINVM_CPUS:-6} "$WINVM" bstart; "$WINVM" wait; fi
T=$(mktemp -d); trap 'rm -rf "$T"; [ $WAS = 0 ] && "$WINVM" stop || true' EXIT

echo "== 외부 바이너리 준비(pdfium.dll, qpdf)"
( cd "$REPO" && tools/fetch-deps.sh win )
echo "== 소스 보내기 ($TAG)"
git -C "$REPO" archive --format=tar.gz -o "$T/src.tgz" "$TAG"
tar -C "$REPO" -czf "$T/res.tgz" resources
printf '%s' "$GHREPO" > "$T/release_repo"
"$WINVM" ssh 'powershell -NoProfile -Command "Remove-Item C:\build\src -Recurse -Force -ErrorAction SilentlyContinue; New-Item -ItemType Directory -Force C:\build\src | Out-Null"'
scp "${SSHOPT[@]}" "$T/src.tgz" "$T/res.tgz" "$T/release_repo" "$REPO/tools/local-build.ps1" "$KEY" tester@127.0.0.1:/C:/build/ >/dev/null
"$WINVM" ssh 'cd /d C:\build && tar -xzf src.tgz -C src && tar -xzf res.tgz -C src && del src.tgz res.tgz'
echo "== 빌드(시험·설치 파일, 수십 분)"
"$WINVM" ssh 'powershell -NoProfile -ExecutionPolicy Bypass -File C:\build\local-build.ps1' | tee "$T/build.log" | tail -n 400
grep -q BUILD-OK "$T/build.log" || die "빌드 실패(위 로그 확인)"

echo "== 결과 가져오기"
mkdir -p "$OUT"
B=C:/build/target/release/bundle/nsis
scp "${SSHOPT[@]}" "tester@127.0.0.1:$B/*-setup.exe" "$OUT/ModuPDF-setup-$VER.exe"
scp "${SSHOPT[@]}" "tester@127.0.0.1:$B/*-setup.exe.sig" "$OUT/ModuPDF-setup-$VER.exe.sig"
SIG=$(cat "$OUT/ModuPDF-setup-$VER.exe.sig")
N=$(git -C "$REPO" show "$TAG:CHANGELOG.md" | awk -v h="## $VER" 'index($0,h)==1{f=1;next} /^## /{f=0} f')
python3 - "$OUT" "$VER" "$GHREPO" "$TAG" "$SIG" "$N" <<'PY'
import json,sys,datetime
out,ver,repo,tag,sig,notes=sys.argv[1:7]
json.dump({"version":ver,"notes":notes.strip(),"pub_date":datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
 "platforms":{"windows-x86_64":{"signature":sig,"url":f"https://github.com/{repo}/releases/download/{tag}/ModuPDF-setup-{ver}.exe"}}},
 open(out+"/latest.json","w"),ensure_ascii=False,indent=2)
PY
cp "$T/build.log" "$OUT/build.log"; ls -l "$OUT"

if [ "$PUBLISH" = --publish ]; then
  echo "== 릴리스 올리기"
  printf '%s\n' "$N" > "$T/notes.md"
  gh release create "$TAG" "$OUT/ModuPDF-setup-$VER.exe" "$OUT/ModuPDF-setup-$VER.exe.sig" "$OUT/latest.json" \
    --repo "$GHREPO" --title "모두의 PDF $VER" --notes-file "$T/notes.md"
else
  echo "빌드만 했습니다. 올리려면 같은 명령에 --publish 를 붙여 다시 실행하세요(다시 빌드합니다)."
fi
