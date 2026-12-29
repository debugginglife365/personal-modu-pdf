#!/usr/bin/env python3
"""서버에서 직접 실행하는 관리자 도구."""

import argparse
import getpass
import sys
import time
from pathlib import Path

from server import DB_PATH, AuthStore, ensure_db


def main() -> None:
    parser = argparse.ArgumentParser(description="ModuPDF OCR 관리자 도구")
    sub = parser.add_subparsers(dest="command", required=True)
    sub.add_parser("admin-code", help="72시간 유효한 관리자 등록 코드를 한 번 출력")
    invite = sub.add_parser("invite", help="초대 코드 발급(72시간, 한 번만 사용)")
    invite.add_argument("name", help="받는 사람 이름")
    sub.add_parser("devices", help="등록 기기 목록")
    revoke = sub.add_parser("revoke", help="기기 열쇠 회수")
    revoke.add_argument("id", type=int)
    args = parser.parse_args()
    conn = ensure_db(DB_PATH)
    store = AuthStore(conn)
    if args.command == "admin-code":
        code, expires = store.make_code("관리자", "admin")
        print(code)
        print(f"만료: {expires}", file=sys.stderr)
    elif args.command == "invite":
        code, expires = store.make_code(args.name.strip()[:200])
        print(f"모두의 PDF 초대 코드: {code}")
        print("앱 설치: https://modu.life-debugging.com 에서 모두의 PDF → Android 다운로드")
        print("앱 오른쪽 위 ⋯ → 서버 정밀 OCR 에 넣어 주세요. 72시간 안에 한 번만 쓸 수 있습니다.")
        print(f"만료: {time.strftime('%m-%d %H:%M', time.localtime(expires))}", file=sys.stderr)
    elif args.command == "devices":
        print("번호  상태    사용   마지막 사용    이름")
        for item in store.list_devices():
            used = time.strftime("%m-%d %H:%M", time.localtime(item["last_used"])) if item["last_used"] else "-"
            state = "중지" if item["revoked"] else "사용 중"
            print(f"{item['id']:<4}  {state:<5}  {item['count']:>3}쪽  {used:<11}  {item['name']}")
    elif args.command == "revoke":
        if not store.revoke(args.id):
            raise SystemExit("해당 기기를 찾을 수 없습니다")


if __name__ == "__main__":
    main()
