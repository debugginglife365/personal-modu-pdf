# Python 보조 읽기. DRM을 해제하지 않으며, 허용된 프로세스에 제공된 바이트만 읽는다.
import sys

def main():
    if len(sys.argv) != 2:
        sys.stderr.write("usage: read_file.py <path>\n")
        return 2
    try:
        with open(sys.argv[1], "rb") as f:
            while True:
                b = f.read(1 << 20)
                if not b:
                    break
                sys.stdout.buffer.write(b)
        sys.stdout.buffer.flush()
    except Exception as e:
        sys.stderr.write("%s: %s\n" % (type(e).__name__, e))
        return 3
    return 0

sys.exit(main())
