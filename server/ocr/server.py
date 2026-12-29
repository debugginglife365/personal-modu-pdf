#!/usr/bin/env python3
"""ModuPDF 정밀 OCR HTTP 서버. 외부 패키지 없이 http.server와 sqlite3만 사용한다."""

from __future__ import annotations

import argparse
import hashlib
import hmac
import json
import multiprocessing
import os
import secrets
import sqlite3
import struct
import subprocess
import threading
import time
from http import HTTPStatus
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import urlsplit


ROOT = Path(__file__).resolve().parent
DB_PATH = Path(os.environ.get("MODUPDF_OCR_DB", Path.home() / ".local/share/modupdf-ocr/ocr.sqlite3"))
MAX_BODY = 15 * 1024 * 1024
MAX_SIDE = 4000
OCR_TIMEOUT = int(os.environ.get("MODUPDF_OCR_TIMEOUT", "150"))
# 모델 올리기 + 첫 생성 확인. 정상은 15초 안팎이다
READY_TIMEOUT = 40
START_TRIES = 4
IDLE_SECONDS = 5 * 60
BAD_LIMIT = 10
BAD_WINDOW = 10 * 60
DAILY_LIMIT = 200


def now() -> int:
    return int(time.time())


def hash_secret(value: str) -> str:
    return hashlib.sha256(value.encode("utf-8")).hexdigest()


def secure_random_code(length: int = 10) -> str:
    alphabet = "ABCDEFGHJKLMNPQRSTUVWXYZ23456789"
    return "".join(secrets.choice(alphabet) for _ in range(length))


def ensure_db(path: Path) -> sqlite3.Connection:
    path.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
    try:
        os.chmod(path.parent, 0o700)
    except OSError:
        pass
    conn = sqlite3.connect(path, timeout=10, check_same_thread=False)
    conn.row_factory = sqlite3.Row
    conn.executescript(
        """
        PRAGMA journal_mode=WAL;
        CREATE TABLE IF NOT EXISTS codes (
            id INTEGER PRIMARY KEY,
            code_hash TEXT NOT NULL,
            kind TEXT NOT NULL CHECK(kind IN ('user','admin')),
            name TEXT,
            expires INTEGER NOT NULL,
            used INTEGER NOT NULL DEFAULT 0,
            created INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS codes_kind_idx ON codes(kind);
        CREATE TABLE IF NOT EXISTS keys (
            id INTEGER PRIMARY KEY,
            key_hash TEXT NOT NULL UNIQUE,
            device TEXT NOT NULL,
            role TEXT NOT NULL CHECK(role IN ('user','admin')),
            created INTEGER NOT NULL,
            last_used INTEGER,
            count INTEGER NOT NULL DEFAULT 0,
            revoked INTEGER NOT NULL DEFAULT 0
        );
        CREATE TABLE IF NOT EXISTS ocr_usage (
            device TEXT NOT NULL,
            day TEXT NOT NULL,
            count INTEGER NOT NULL DEFAULT 0,
            PRIMARY KEY(device, day)
        );
        """
    )
    conn.commit()
    try:
        os.chmod(path, 0o600)
    except OSError:
        pass
    return conn


def image_size(data: bytes) -> tuple[int, int] | None:
    if data.startswith(b"\x89PNG\r\n\x1a\n") and len(data) >= 24:
        return struct.unpack(">II", data[16:24])
    if not data.startswith(b"\xff\xd8"):
        return None
    pos = 2
    while pos + 9 <= len(data):
        if data[pos] != 0xFF:
            pos += 1
            continue
        marker = data[pos + 1]
        pos += 2
        if marker in (0xD8, 0xD9):
            continue
        if pos + 2 > len(data):
            return None
        length = struct.unpack(">H", data[pos:pos + 2])[0]
        if length < 2 or pos + length > len(data):
            return None
        if marker in set(range(0xC0, 0xC4)) | set(range(0xC5, 0xC8)) | set(range(0xC9, 0xCC)) | set(range(0xCD, 0xD0)):
            if length >= 7:
                return struct.unpack(">HH", data[pos + 3:pos + 7])[::-1]
            return None
        pos += length
    return None


def client_ip(handler: BaseHTTPRequestHandler) -> str:
    forwarded = handler.headers.get("CF-Connecting-IP", "").strip()
    return forwarded[:128] if forwarded else handler.client_address[0]


class RateLimiter:
    def __init__(self) -> None:
        self.lock = threading.Lock()
        self.by_ip: dict[str, list[float]] = {}
        self.total: list[float] = []

    def allowed(self, ip: str) -> bool:
        cutoff = time.time() - BAD_WINDOW
        with self.lock:
            self.total = [t for t in self.total if t >= cutoff]
            entries = [t for t in self.by_ip.get(ip, []) if t >= cutoff]
            if len(entries) >= BAD_LIMIT or len(self.total) >= BAD_LIMIT * 100:
                self.by_ip[ip] = entries
                return False
            entries.append(time.time())
            self.by_ip[ip] = entries
            self.total.append(entries[-1])
            return True


class AuthStore:
    def __init__(self, conn: sqlite3.Connection) -> None:
        self.conn = conn
        self.lock = threading.Lock()

    def make_code(self, name: str, kind: str = "user") -> tuple[str, int]:
        code = secure_random_code()
        expiry = now() + 72 * 60 * 60
        with self.lock:
            self.conn.execute("INSERT INTO codes(code_hash,kind,name,expires,created) VALUES(?,?,?,?,?)", (hash_secret(code), kind, name, expiry, now()))
            self.conn.commit()
        return code, expiry

    def redeem(self, code: str, device: str) -> tuple[str, str] | None:
        if not code or not device or len(device) > 200:
            return None
        code_hash = hash_secret(code)
        with self.lock:
            rows = self.conn.execute("SELECT * FROM codes WHERE used=0 AND expires>?", (now(),)).fetchall()
            selected = next((r for r in rows if hmac.compare_digest(r["code_hash"], code_hash)), None)
            if selected is None:
                return None
            role = selected["kind"]
            key = secrets.token_urlsafe(32)
            if role == "user" and selected["name"]:
                device = f"{selected['name']} ({device})"
            self.conn.execute("UPDATE codes SET used=1 WHERE id=?", (selected["id"],))
            self.conn.execute("INSERT INTO keys(key_hash,device,role,created,last_used,count) VALUES(?,?,?,?,?,0)", (hash_secret(key), device, role, now(), now()))
            self.conn.commit()
            return key, role

    def authenticate(self, key: str) -> sqlite3.Row | None:
        if not key:
            return None
        key_hash = hash_secret(key)
        with self.lock:
            rows = self.conn.execute("SELECT * FROM keys WHERE revoked=0").fetchall()
            row = next((r for r in rows if hmac.compare_digest(r["key_hash"], key_hash)), None)
            if row:
                self.conn.execute("UPDATE keys SET last_used=? WHERE id=?", (now(), row["id"]))
                self.conn.commit()
            return row

    def list_devices(self) -> list[dict]:
        with self.lock:
            rows = self.conn.execute("SELECT id,device,role,created,last_used,count,revoked FROM keys ORDER BY id").fetchall()
        return [{"id": r["id"], "name": r["device"], "role": r["role"], "created": r["created"], "last_used": r["last_used"], "count": r["count"], "revoked": bool(r["revoked"])} for r in rows]

    def revoke(self, key_id: int) -> bool:
        with self.lock:
            cur = self.conn.execute("UPDATE keys SET revoked=1 WHERE id=?", (key_id,))
            self.conn.commit()
            return cur.rowcount == 1

    def consume_page(self, key_id: int, device: str) -> bool:
        day = time.strftime("%Y-%m-%d", time.localtime())
        with self.lock:
            row = self.conn.execute("SELECT count FROM ocr_usage WHERE device=? AND day=?", (device, day)).fetchone()
            if row and row["count"] >= DAILY_LIMIT:
                return False
            self.conn.execute("INSERT INTO ocr_usage(device,day,count) VALUES(?,?,1) ON CONFLICT(device,day) DO UPDATE SET count=count+1", (device, day))
            self.conn.execute("UPDATE keys SET count=count+1,last_used=? WHERE id=?", (now(), key_id))
            self.conn.commit()
            return True


class WorkerClient:
    def __init__(self, fake: bool = False) -> None:
        self.fake = fake
        self.lock = threading.Lock()
        self.proc: multiprocessing.Process | None = None
        self.conn = None
        self.last_used = 0.0

    def _start(self) -> None:
        parent, child = multiprocessing.Pipe()
        from worker import run_worker
        self.proc = multiprocessing.Process(target=run_worker, args=(child, self.fake), daemon=True)
        self.proc.start()
        child.close()
        self.conn = parent

    def _ready(self) -> None:
        """올리다 멈춘 작업자는 버리고 다시 띄운다."""
        for _ in range(START_TRIES):
            self._stop()
            self._start()
            try:
                if self.conn.poll(READY_TIMEOUT) and self.conn.recv() == "ready":
                    return
            except (EOFError, OSError):
                pass
        self._stop()
        raise RuntimeError("OCR 모델을 올리지 못했습니다")

    def _stop(self) -> None:
        if self.proc and self.proc.is_alive():
            self.proc.terminate()
            self.proc.join(5)
            if self.proc.is_alive():
                self.proc.kill()
                self.proc.join(5)
        if self.conn:
            self.conn.close()
        self.proc = None
        self.conn = None

    def loaded(self) -> bool:
        return self.proc is not None and self.proc.is_alive()

    def idle_cleanup(self) -> None:
        with self.lock:
            if self.proc and time.time() - self.last_used > IDLE_SECONDS:
                self._stop()

    def run(self, data: bytes) -> list[dict]:
        with self.lock:
            if self.proc is None or not self.proc.is_alive():
                self._ready()
            self.last_used = time.time()
            try:
                self.conn.send(data)
                if not self.conn.poll(OCR_TIMEOUT):
                    self._stop()
                    raise TimeoutError
                result = self.conn.recv()
                self.last_used = time.time()
                if isinstance(result, dict) and "error" in result:
                    raise RuntimeError(result["error"])
                return result
            except (EOFError, OSError):
                self._stop()
                raise RuntimeError("OCR 작업자가 종료되었습니다")


class AppState:
    def __init__(self, db_path: Path = DB_PATH, worker: WorkerClient | None = None) -> None:
        self.auth = AuthStore(ensure_db(db_path))
        self.worker = worker or WorkerClient(os.environ.get("MODUPDF_OCR_FAKE_WORKER") == "1")
        self.rate = RateLimiter()
        self.ocr_lock = threading.Lock()
        self.ocr_waiting = 0
        self._ocr_gate = threading.Lock()
        self.cleanup_thread = threading.Thread(target=self._cleanup_loop, daemon=True)
        self.cleanup_thread.start()

    def _cleanup_loop(self) -> None:
        while True:
            time.sleep(30)
            self.worker.idle_cleanup()

    def reserve_ocr(self) -> bool:
        """처리 중 1건과 대기 3건까지 받는다."""
        with self.ocr_lock:
            if self.ocr_waiting >= 4:
                return False
            self.ocr_waiting += 1
            return True

    def release_ocr(self) -> None:
        with self.ocr_lock:
            self.ocr_waiting -= 1

    def resources_busy(self) -> bool:
        if self.worker.fake:
            return False
        try:
            available = 0
            for line in Path("/proc/meminfo").read_text().splitlines():
                if line.startswith("MemAvailable:"):
                    available = int(line.split()[1]) * 1024
                    break
            loaded = self.worker.loaded()
            if available < (2 if loaded else 6) * 1024**3:
                return True
            swap_total = swap_free = 0
            for line in Path("/proc/meminfo").read_text().splitlines():
                if line.startswith("SwapTotal:"):
                    swap_total = int(line.split()[1])
                elif line.startswith("SwapFree:"):
                    swap_free = int(line.split()[1])
            if swap_total and (swap_total - swap_free) / swap_total > 0.8:
                return True
            if loaded:
                return False
            result = subprocess.run(["nvidia-smi", "--query-gpu=memory.free", "--format=csv,noheader,nounits"], capture_output=True, text=True, timeout=3, check=True)
            free = [int(line.strip()) for line in result.stdout.splitlines() if line.strip().isdigit()]
            return not free or max(free) * 1024**2 < 9 * 1024**3
        except (OSError, ValueError, subprocess.SubprocessError):
            return True


class Handler(BaseHTTPRequestHandler):
    server_version = "ModuPDF-OCR/1"
    state: AppState

    def log_message(self, fmt: str, *args) -> None:
        # 이미지, OCR 텍스트, 코드, 열쇠를 로그에 남기지 않는다.
        return

    def send_json(self, status: int, payload: dict | list) -> None:
        raw = json.dumps(payload, ensure_ascii=False, separators=(",", ":")).encode()
        self.send_response(status)
        self.send_header("Content-Type", "application/json; charset=utf-8")
        self.send_header("Content-Length", str(len(raw)))
        self.end_headers()
        self.wfile.write(raw)

    def read_json(self, limit: int = 64 * 1024) -> dict | None:
        try:
            length = int(self.headers.get("Content-Length", "-1"))
        except ValueError:
            return None
        if length < 0 or length > limit:
            return None
        try:
            obj = json.loads(self.rfile.read(length))
            return obj if isinstance(obj, dict) else None
        except (json.JSONDecodeError, UnicodeDecodeError):
            return None

    def auth(self) -> sqlite3.Row | None:
        header = self.headers.get("Authorization", "")
        prefix = "Bearer "
        key = header[len(prefix):].strip() if header.startswith(prefix) else ""
        row = self.state.auth.authenticate(key)
        if row is None and not self.state.rate.allowed(client_ip(self)):
            self.send_json(429, {"error": "인증 시도가 너무 많습니다"})
            return None
        if row is None:
            self.send_json(401, {"error": "열쇠가 올바르지 않습니다"})
        return row

    def do_POST(self) -> None:
        path = urlsplit(self.path).path
        if path == "/v1/redeem":
            if not self.state.rate.allowed(client_ip(self)):
                self.send_json(429, {"error": "인증 시도가 너무 많습니다"}); return
            body = self.read_json()
            if not body or not isinstance(body.get("code"), str) or not isinstance(body.get("device"), str):
                self.send_json(400, {"error": "code와 device가 필요합니다"}); return
            result = self.state.auth.redeem(body["code"], body["device"])
            if not result:
                self.send_json(429 if not self.state.rate.allowed(client_ip(self)) else 401, {"error": "초대 코드가 올바르지 않거나 만료되었습니다"}); return
            self.send_json(200, {"key": result[0], "role": result[1]}); return
        row = self.auth()
        if row is None:
            return
        if path == "/v1/ocr":
            if not self.state.reserve_ocr():
                self.send_json(429, {"error": "OCR 요청이 많습니다"}); return
            try:
                length = int(self.headers.get("Content-Length", "-1"))
                if length < 1 or length > MAX_BODY:
                    self.send_json(413, {"error": "그림은 15MB 이하여야 합니다"}); return
                data = self.rfile.read(length)
                if len(data) != length or not (data.startswith(b"\xff\xd8") or data.startswith(b"\x89PNG\r\n\x1a\n")):
                    self.send_json(400, {"error": "JPEG 또는 PNG 그림만 지원합니다"}); return
                size = image_size(data)
                if not size or max(size) > MAX_SIDE or min(size) <= 0:
                    self.send_json(400, {"error": "그림의 긴 변은 4000px 이하여야 합니다"}); return
                if not self.state.auth.consume_page(row["id"], row["device"]):
                    self.send_json(429, {"error": "기기당 하루 OCR 한도를 넘었습니다"}); return
                with self.state._ocr_gate:
                    # 기다리는 동안 상황이 달라질 수 있어 작업 직전에 확인한다
                    if self.state.resources_busy():
                        self.send_json(503, {"error": "지금 서버가 바쁩니다"}); return
                    result = self.state.worker.run(data)
                self.send_json(200, {"blocks": result})
            except TimeoutError:
                self.send_json(504, {"error": "OCR 시간이 초과되었습니다"})
            except Exception:
                self.send_json(500, {"error": "OCR 처리에 실패했습니다"})
            finally:
                self.state.release_ocr()
            return
        if row["role"] != "admin":
            self.send_json(403, {"error": "관리자만 사용할 수 있습니다"}); return
        if path == "/v1/admin/invites":
            body = self.read_json()
            if not body or not isinstance(body.get("name"), str) or not body["name"].strip():
                self.send_json(400, {"error": "name이 필요합니다"}); return
            code, expiry = self.state.auth.make_code(body["name"].strip()[:200])
            self.send_json(200, {"code": code, "expires": expiry}); return
        if path == "/v1/admin/revoke":
            body = self.read_json()
            if not body or not isinstance(body.get("id"), int):
                self.send_json(400, {"error": "id가 필요합니다"}); return
            if not self.state.auth.revoke(body["id"]):
                self.send_json(404, {"error": "기기를 찾을 수 없습니다"}); return
            self.send_json(200, {"ok": True}); return
        self.send_json(404, {"error": "경로를 찾을 수 없습니다"})

    def do_GET(self) -> None:
        path = urlsplit(self.path).path
        row = self.auth()
        if row is None:
            return
        if path == "/v1/me":
            self.send_json(200, {"role": row["role"], "device": row["device"]}); return
        if path == "/v1/admin/devices":
            if row["role"] != "admin":
                self.send_json(403, {"error": "관리자만 사용할 수 있습니다"}); return
            self.send_json(200, self.state.auth.list_devices()); return
        self.send_json(404, {"error": "경로를 찾을 수 없습니다"})


def main() -> None:
    parser = argparse.ArgumentParser(description="ModuPDF 정밀 OCR 서버")
    parser.add_argument("--host", default="127.0.0.1")
    parser.add_argument("--port", type=int, default=8177)
    args = parser.parse_args()
    state = AppState()
    Handler.state = state
    ThreadingHTTPServer((args.host, args.port), Handler).serve_forever()


if __name__ == "__main__":
    main()
