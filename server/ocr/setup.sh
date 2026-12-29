#!/usr/bin/env bash
# 서비스를 ~/.local/share/modupdf-ocr 에 설치하거나 갱신한다. 켜기: systemctl --user enable --now modupdf-ocr
set -euo pipefail
cd "$(dirname "$0")"
D="$HOME/.local/share/modupdf-ocr"
mkdir -p "$D/app" "$HOME/.config/systemd/user" && chmod 700 "$D"
cp server.py worker.py admin.py "$D/app/"
UV=${UV:-uv}
[ -x "$D/venv/bin/python" ] || "$UV" venv -p 3.12 "$D/venv"
"$UV" pip install -p "$D/venv" paddlepaddle-gpu==3.2.1 --index-url https://www.paddlepaddle.org.cn/packages/stable/cu126/
"$UV" pip install -p "$D/venv" "paddleocr[doc-parser]==3.8.0"
cp modupdf-ocr.service "$HOME/.config/systemd/user/"
systemctl --user daemon-reload
echo "설치 완료. 관리자 코드: $D/venv/bin/python $D/app/admin.py admin-code"
