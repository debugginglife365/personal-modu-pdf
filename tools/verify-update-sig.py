#!/usr/bin/env python3
"""업데이트 서명(.sig)이 앱에 든 공개키(tauri.conf.json)로 검증되는지 확인한다. 키·서명 값은 출력하지 않는다.
사용: verify-update-sig.py <파일> <파일.sig> <tauri.conf.json>"""
import base64, hashlib, json, sys
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PublicKey

def lines(b64text):
    return base64.b64decode(b64text.strip()).decode().splitlines()

path, sig_path, conf = sys.argv[1:4]
pub = base64.b64decode(lines(json.load(open(conf))["plugins"]["updater"]["pubkey"])[1])
s = lines(open(sig_path).read())
sig = base64.b64decode(s[1])
if pub[2:10] != sig[2:10]:
    sys.exit("서명 키 ID가 앱의 공개키와 다릅니다")
key = Ed25519PublicKey.from_public_bytes(pub[10:])
data = open(path, "rb").read()
if sig[:2] == b"ED":
    data = hashlib.blake2b(data).digest()
key.verify(sig[10:], data)                                             # 파일 서명
key.verify(base64.b64decode(s[3]), sig[10:] + s[2].split(": ", 1)[1].encode())  # 주석 서명
print("SIGNATURE-OK: 앱의 공개키로 검증됨")
