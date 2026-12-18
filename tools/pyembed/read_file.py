# 호환 읽기: 파일 내용을 그대로 표준 출력으로 내보낸다(문서 보안(DRM) 프로그램이 이 프로그램에게만 복호화해 줄 때 쓴다).
# 파일을 새로 만들지 않는다. 오류는 표준 오류와 종료 코드로 알린다.
import sys

def main():
    if len(sys.argv) != 2:
        sys.stderr.write("usage: read_file.py <path>\n")
        return 2
    try:
        out = sys.stdout.buffer
        with open(sys.argv[1], "rb") as f:
            while True:
                b = f.read(1 << 20)
                if not b:
                    break
                out.write(b)
        out.flush()
    except Exception as e:  # noqa: BLE001
        sys.stderr.write("%s: %s\n" % (type(e).__name__, e))
        return 3
    return 0

sys.exit(main())
