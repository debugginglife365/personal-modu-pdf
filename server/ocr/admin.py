#!/usr/bin/env python3
"""서버에서 직접 실행하는 관리자 도구."""

import argparse
import getpass
import sys
from pathlib import Path

from server import DB_PATH, AuthStore, ensure_db


def main() -> None:
    parser = argparse.ArgumentParser(description="ModuPDF OCR 관리자 도구")
    sub = parser.add_subparsers(dest="command", required=True)
    sub.add_parser("admin-code", help="72시간 유효한 관리자 등록 코드를 한 번 출력")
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
    elif args.command == "devices":
        for item in store.list_devices():
            print(f"{item['id']}\t{item['name']}\t{item['role']}\t{item['created']}\t{item['last_used']}\t{item['count']}\t{int(item['revoked'])}")
    elif args.command == "revoke":
        if not store.revoke(args.id):
            raise SystemExit("해당 기기를 찾을 수 없습니다")


if __name__ == "__main__":
    main()
