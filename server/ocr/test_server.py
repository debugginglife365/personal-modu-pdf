#!/usr/bin/env python3
import io
import json
import struct
import sys
import tempfile
import threading
import unittest
from http.client import HTTPConnection
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from server import AppState, Handler, ThreadingHTTPServer, WorkerClient, hash_secret, ensure_db


def png(width=2, height=2):
    # 서버의 헤더 검증만 필요하므로 유효한 IHDR 시그니처를 가진 최소 바이트를 만든다.
    return b"\x89PNG\r\n\x1a\n" + b"\x00\x00\x00\rIHDR" + struct.pack(">II", width, height) + b"\x08\x02\x00\x00\x00" + b"x"


class ServerTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.state = AppState(Path(self.tmp.name) / "db.sqlite3", WorkerClient(fake=True))
        Handler.state = self.state
        self.httpd = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.thread = threading.Thread(target=self.httpd.serve_forever, daemon=True)
        self.thread.start()
        self.port = self.httpd.server_address[1]

    def tearDown(self):
        self.httpd.shutdown(); self.httpd.server_close(); self.tmp.cleanup()

    def request(self, method, path, body=None, key=None, headers=None):
        conn = HTTPConnection("127.0.0.1", self.port, timeout=5)
        hdr = {"Content-Type": "application/json"}
        if key: hdr["Authorization"] = f"Bearer {key}"
        if headers: hdr.update(headers)
        conn.request(method, path, body, hdr)
        res = conn.getresponse(); raw = res.read()
        conn.close()
        try: data = json.loads(raw)
        except json.JSONDecodeError: data = raw
        return res.status, data

    def test_redeem_ocr_revoke_and_admin(self):
        admin_code, _ = self.state.auth.make_code("관리자", "admin")
        status, admin = self.request("POST", "/v1/redeem", json.dumps({"code": admin_code, "device": "server"}))
        self.assertEqual(status, 200); self.assertEqual(admin["role"], "admin")
        status, invite = self.request("POST", "/v1/admin/invites", json.dumps({"name": "휴대폰"}), admin["key"])
        self.assertEqual(status, 200)
        status, user = self.request("POST", "/v1/redeem", json.dumps({"code": invite["code"], "device": "phone"}))
        self.assertEqual(status, 200)
        status, body = self.request("POST", "/v1/ocr", png(), user["key"], {"Content-Type": "image/png"})
        self.assertEqual(status, 200); self.assertEqual(body["blocks"][0]["text"], "가짜 OCR 결과")
        status, _ = self.request("GET", "/v1/admin/devices", key=admin["key"])
        self.assertEqual(status, 200)
        status, _ = self.request("POST", "/v1/admin/revoke", json.dumps({"id": 2}), admin["key"])
        self.assertEqual(status, 200)
        status, _ = self.request("GET", "/v1/me", key=user["key"])
        self.assertEqual(status, 401)

    def test_reuse_expiry_and_bad_rate_limit(self):
        code, _ = self.state.auth.make_code("폰")
        status, first = self.request("POST", "/v1/redeem", json.dumps({"code": code, "device": "one"}))
        self.assertEqual(status, 200)
        status, _ = self.request("POST", "/v1/redeem", json.dumps({"code": code, "device": "two"}))
        self.assertEqual(status, 401)
        with self.state.auth.lock:
            self.state.auth.conn.execute("UPDATE codes SET expires=0")
            self.state.auth.conn.commit()
        expired, _ = self.state.auth.make_code("만료")
        with self.state.auth.lock:
            self.state.auth.conn.execute("UPDATE codes SET expires=0 WHERE code_hash=?", (hash_secret(expired),)); self.state.auth.conn.commit()
        status, _ = self.request("POST", "/v1/redeem", json.dumps({"code": expired, "device": "three"}))
        self.assertEqual(status, 401)
        for _ in range(12):
            status, _ = self.request("GET", "/v1/me", key="wrong")
        self.assertEqual(status, 429)

    def test_size_limit(self):
        code, _ = self.state.auth.make_code("폰")
        _, user = self.request("POST", "/v1/redeem", json.dumps({"code": code, "device": "big"}))
        status, _ = self.request("POST", "/v1/ocr", b"", user["key"], {"Content-Type": "image/jpeg", "Content-Length": str(15 * 1024 * 1024 + 1)})
        self.assertEqual(status, 413)


class BoxTest(unittest.TestCase):
    def test_boxes_follow_rotation(self):
        import worker

        class R:
            def __init__(self, angle):
                self.json = {"res": {"width": 100, "height": 200, "doc_preprocessor_res": {"angle": angle},
                                     "parsing_res_list": [{"block_content": "<td>가</td>", "block_bbox": [10, 20, 30, 60]},
                                                          {"block_content": "", "block_bbox": [0, 0, 1, 1]}]}}

        def box(angle):
            b = worker.result_to_blocks(R(angle))
            self.assertEqual(len(b), 1)
            return tuple(round(b[0][k], 3) for k in "xywh")

        self.assertEqual(box(0), (0.1, 0.1, 0.2, 0.2))
        self.assertEqual(box(270), (0.1, 0.7, 0.2, 0.2))
        self.assertEqual(box(90), (0.7, 0.1, 0.2, 0.2))
        self.assertEqual(box(180), (0.7, 0.7, 0.2, 0.2))

if __name__ == "__main__":
    unittest.main()
