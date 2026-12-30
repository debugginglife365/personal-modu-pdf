# 호환 열기(pypdf): PDF 엔진(PDFium)과 복구 도구(qpdf)가 모두 열지 못한 PDF를 pypdf로 읽어 새 PDF로 다시 쓴다.
#
# 왜 pypdf인가: 일부 스캐너·복합기가 만든 PDF는 구조가 표준에서 조금씩 벗어나 있어, 엄격한 파서는 열지 못한다.
# 회사에서 이런 파일을 이미 pypdf로 문제없이 처리해 왔기 때문에,
# 새 라이브러리를 찾는 대신 검증된 pypdf를 그대로 쓴다.
#
# 사용법: pdf_rewrite.py <입력.pdf> <출력.pdf>   (앱이 만든 임시 파일만 넘긴다. 원본 파일은 건드리지 않는다)
#         pdf_rewrite.py --version
# 암호는 표준 입력 첫 줄로 받는다(명령줄에 남기지 않기 위해). 없으면 빈 줄.
# 결과: 표준 출력 마지막 줄에 JSON 한 줄. 성공 {"ok":true,"pages":N} / 실패 {"ok":false,"error_type":..,"message":..}
# 종료 코드도 성공 0, 실패 1로 맞춘다.
import json
import os
import sys

# Linux판은 시스템 python3로 실행하므로(-I는 스크립트 폴더를 뺀다) 동봉한 pypdf의 위치를 알려 준다
if sys.platform != "win32":
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8")
if hasattr(sys.stderr, "reconfigure"):
    sys.stderr.reconfigure(encoding="utf-8")


def emit(ok, **kw):
    print(json.dumps({"ok": ok, **kw}, ensure_ascii=False))
    sys.stdout.flush()
    sys.exit(0 if ok else 1)


def main():
    try:
        import pypdf
        from pypdf import PdfReader, PdfWriter
    except Exception as e:  # noqa: BLE001
        emit(False, error_type="ImportError", message="pypdf를 불러오지 못했습니다: %s" % e)

    if sys.argv[1:] == ["--version"]:
        emit(True, pypdf=pypdf.__version__, python=sys.version.split()[0])
    if len(sys.argv) != 3:
        emit(False, error_type="Usage", message="usage: pdf_rewrite.py <in.pdf> <out.pdf>")
    src, dst = sys.argv[1], sys.argv[2]
    password = ""
    try:
        password = (sys.stdin.readline() or "").rstrip("\r\n")
    except Exception:  # noqa: BLE001
        password = ""

    try:
        reader = PdfReader(src, strict=False)
    except Exception as e:  # noqa: BLE001
        emit(False, error_type="PdfOpenError", message="%s: %s" % (type(e).__name__, e))
    if reader.is_encrypted:
        try:
            r = reader.decrypt(password)
        except Exception as e:  # noqa: BLE001
            emit(False, error_type="DecryptError", message="%s: %s" % (type(e).__name__, e))
        if not r:
            emit(False, error_type="PasswordError", message="암호가 필요하거나 맞지 않습니다")
    try:
        n = len(reader.pages)
        if n == 0:
            emit(False, error_type="NoPages", message="쪽을 하나도 찾지 못했습니다")
        writer = PdfWriter()
        for p in reader.pages:
            writer.add_page(p)
        with open(dst, "wb") as f:
            writer.write(f)
    except SystemExit:
        raise
    except Exception as e:  # noqa: BLE001
        emit(False, error_type="WriteError", message="%s: %s" % (type(e).__name__, e))
    emit(True, pages=n)


main()
