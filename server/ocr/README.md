# ModuPDF 정밀 OCR 서비스

안드로이드에서 받은 JPEG 또는 PNG 한 쪽을 PaddleOCR-VL로 읽는 개인 초대형 서비스다. 서버는 `127.0.0.1:8177`에서만 열리며, 외부 공개는 별도의 역방향 프록시에서 담당한다.

## 설치와 실행

서버에서 다음을 실행한다.

```bash
./setup.sh
```

관리자 코드는 서버에서만 만든다.

```bash
.venv/bin/python admin.py admin-code
```

서비스는 사용자 systemd에 등록할 수 있다. 이 저장소의 파일을 수정하지 않고 `~/.config/systemd/user/`에 복사한 뒤 `systemctl --user daemon-reload`와 `systemctl --user enable --now modupdf-ocr.service`를 실행한다.

## API

모든 인증 요청은 `Authorization: Bearer <key>`를 사용한다. `POST /v1/redeem`은 `{"code":"...","device":"..."}`를 받고 한 번만 사용되는 72시간 초대 코드로 열쇠를 발급한다. `GET /v1/me`, `POST /v1/ocr`, 관리자 초대·기기·회수 API를 제공한다.

그림은 최대 15MB, 긴 변 4000px이며 기기당 하루 200쪽이다. OCR은 한 번에 한 건만 실행되고 세 건까지 대기한다. 처리 직후 임시 그림은 삭제된다.
