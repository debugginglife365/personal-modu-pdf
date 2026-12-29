#!/usr/bin/env python3
"""요청 시 별도 프로세스에서 PaddleOCR-VL을 올려 처리한다."""

from __future__ import annotations

import html
import os
import re
import tempfile
from pathlib import Path


def clean_text(value: str) -> str:
    value = re.sub(r"<[^>]*>", " ", value)
    value = html.unescape(value)
    value = re.sub(r"[ \t]+", " ", value)
    return value.strip()


def clean_table_text(value: str) -> str:
    value = re.sub(r"</tr\s*>", "\n", value, flags=re.IGNORECASE)
    value = re.sub(r"<br\s*/?>", "\n", value, flags=re.IGNORECASE)
    return clean_text(value)


def to_input(x: float, y: float, angle: int) -> tuple[float, float]:
    """모델이 바로 세운 그림의 좌표(0~1)를 보낸 그림의 좌표로 되돌린다."""
    if angle == 90:
        return 1 - y, x
    if angle == 180:
        return 1 - x, 1 - y
    if angle == 270:
        return y, 1 - x
    return x, y


def result_to_blocks(result) -> list[dict]:
    """PaddleOCR-VL 결과({"res": {width, height, parsing_res_list, ...}})를 읽는 순서대로 바꾼다."""
    payload = result.json
    res = payload.get("res", payload)
    width, height = float(res["width"]), float(res["height"])
    angle = int((res.get("doc_preprocessor_res") or {}).get("angle") or 0)
    blocks = []
    for item in res.get("parsing_res_list") or []:
        text = clean_table_text(str(item.get("block_content") or ""))
        if not text:
            continue
        x0, y0, x1, y1 = (float(v) for v in item["block_bbox"])
        ax, ay = to_input(x0 / width, y0 / height, angle)
        bx, by = to_input(x1 / width, y1 / height, angle)
        left, top = max(0.0, min(ax, bx)), max(0.0, min(ay, by))
        right, bottom = min(1.0, max(ax, bx)), min(1.0, max(ay, by))
        blocks.append({"text": text, "x": round(left, 6), "y": round(top, 6),
                       "w": round(right - left, 6), "h": round(bottom - top, 6)})
    return blocks


def load_engine():
    """모델을 올리고 글자가 있는 작은 그림으로 한 번 돌린다.

    PaddleOCR-VL 은 올린 직후 첫 생성에서 가끔 멈춘다(2026-12-29 확인, 8번 중 2번).
    부모가 정한 시간 안에 "준비" 신호가 없으면 이 프로세스를 버리고 다시 띄운다.
    """
    from PIL import Image, ImageDraw, ImageFont
    from paddleocr import PaddleOCRVL

    engine = PaddleOCRVL(use_doc_orientation_classify=True, use_doc_unwarping=False)
    image = Image.new("RGB", (900, 500), "white")
    draw = ImageDraw.Draw(image)
    font = ImageFont.load_default(size=44)
    for row, text in enumerate(("Warm up page 1234567890", "The quick brown fox jumps", "over the lazy dog.")):
        draw.text((60, 80 + row * 90), text, fill="black", font=font)
    with tempfile.TemporaryDirectory(prefix="modupdf-warm-") as folder:
        path = str(Path(folder) / "warm.png")
        image.save(path)
        list(engine.predict(path))
    return engine


def run_worker(conn, fake: bool = False) -> None:
    engine = None if fake else load_engine()
    conn.send("ready")
    while True:
        data = conn.recv()
        if fake:
            conn.send([{"text": "가짜 OCR 결과", "x": 0, "y": 0, "w": 1, "h": 1}])
            continue
        try:
            suffix = ".png" if data.startswith(b"\x89PNG") else ".jpg"
            path = None
            try:
                fd, path = tempfile.mkstemp(prefix="modupdf-ocr-", suffix=suffix)
                with os.fdopen(fd, "wb") as out:
                    out.write(data)
                blocks = []
                for result in engine.predict(path):
                    blocks.extend(result_to_blocks(result))
                conn.send(blocks)
            finally:
                if path:
                    try:
                        Path(path).unlink()
                    except FileNotFoundError:
                        pass
        except Exception:
            # 부모에는 내용 없는 일반 오류만 전달하고 traceback은 기록하지 않는다.
            conn.send({"error": "PaddleOCR-VL 작업에 실패했습니다"})

