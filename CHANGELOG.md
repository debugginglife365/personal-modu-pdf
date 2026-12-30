# Changelog

## 0.2.14 (2026-12-30)
- Linux(Ubuntu 24.04 이상) `.deb` 판을 처음 공개했습니다. Windows판과 다른 점은 docs/LINUX.md에 있습니다.
- 모두의 캡쳐(0.6.0 이상)의 PDF 버튼으로 캡처를 새 문서로 열거나, 보고 있는 문서 맨 뒤에 붙일 수 있습니다.
- 캡처한 그림을 Ctrl+V로 붙여 넣을 수 있습니다. 본문에서 붙이면 보고 있는 쪽 위에 올라가 옮기고 크기를 바꿀 수 있고, 썸네일·페이지 정리에서 붙이면 새 쪽이 됩니다. 열린 문서가 없으면 새 문서를 만듭니다.

## 0.2.13 (2026-12-23)
- 왼쪽 썸네일에서도 Ctrl+클릭(하나씩), Shift+클릭(범위)으로 여러 쪽을 고를 수 있습니다. 고른 쪽을 함께 끌어 옮기거나 삭제·회전합니다.
- 썸네일과 페이지 정리에서 고른 쪽을 Ctrl+C, Ctrl+V로 다른 탭이나 다른 창의 문서에 붙여 넣을 수 있습니다(선택한 쪽 뒤, 선택이 없으면 맨 뒤).

## 0.2.12 (2026-12-23)
- Python 보조 읽기로 파일을 열 때마다 뜨던 안내를 없앴습니다.

## 0.2.11 (2026-12-23)
- PDF 파일로 앱을 열 때 화면이 뜨는 동안 파일을 미리 읽어 여는 시간을 줄였습니다.
- 앱 화면을 띄울 때 프록시 설정을 확인하지 않아, 프록시를 쓰는 네트워크에서 화면이 늦게 뜨던 시간을 줄였습니다(업데이트 확인에는 영향 없음).

## 0.2.10 (2026-12-23)
- 용량 줄이기에서 "그림으로 변환"을 골라도 글자를 유지하는 방식이 더 작으면 그 결과를 저장하고 알려 줍니다.
- 용량 줄이기 결과에 전후 용량과 감소율을 보여 주고, 단계 이름을 방식이 드러나게 바꿨습니다.
- 파일 이름이 길 때 일괄 처리 창이 옆으로 밀리던 문제를 고쳤습니다.
- PDF 파일로 앱을 열 때 3초가 넘게 걸리면 어느 구간에서 걸렸는지 알려 줍니다.

## 0.2.9 (2026-12-22)
- PDF 파일로 앱을 시작할 때 다른 초기화가 끝나기를 기다리지 않고 파일을 열기 시작합니다.
- 파일을 여는 동안 준비 상태를 표시하고, 새 문서를 보기 화면으로 엽니다.

## 0.2.8 (2026-12-22)
- 저장할 때 여러 쪽이 함께 쓰는 글꼴·그림이 쪽마다 중복돼 파일이 커지던 문제를 고쳤습니다(10쪽 시험 문서 25MB → 2.6MB, 저장도 빨라짐).
- 새 도구: PDF → Word(docx), PDF → PowerPoint(쪽마다 그림 한 장), Word·PowerPoint → PDF. PC에 설치된 MS Office를 사용합니다.
- 새 도구: 기울어진 스캔 바로잡기(자동 또는 각도 직접 지정, 실행 취소 가능).
- 새 도구: 표 → Excel. 표 영역을 끌어 고르고 미리보기에서 열 경계를 고친 뒤 xlsx로 저장합니다.

## 0.2.7 (2026-12-21)
- Added `Python 보조 읽기` for files whose direct bytes are not a PDF. It runs the bundled `python.exe` and `read_file.py` as a separate helper process; If a security product provides decrypted bytes only to allowed processes, the helper may read those bytes.
- Renamed the user-facing wording to Python helper reading.

## 0.2.6 (2026-12-21)
- Compatibility open (pypdf): some scanner/copier PDFs that the PDF engine (PDFium) and the repair tool (qpdf) could
  not open are now read with pypdf and rewritten into a clean PDF, then opened (with a warning to check the content).
  The installer bundles the official Python embeddable package with pypdf 6.21.2 again (`python\` folder). Only a
  temporary copy of the file is passed to it, never the original path. Settings → "환경 점검" shows its status.
- Removed the "보안팀 요청 문구 복사" button (settings and the open-failure dialog) and the hints that told users to
  ask a security team.

## 0.2.5 (2026-12-21)
- Fixed: adding text (also watermark or page numbers) made the saved file much larger because the whole Korean font
  was embedded. Only the characters actually used are embedded now.

## 0.2.4 (2026-12-21)
- New "Insert" tab (F9) next to view / organize / masking / signature: type text, add images, highlight, memo, date,
  check mark, watermark and page numbers from one panel.
- Text you added can now be restyled: size, color and bold.
- The masking tab is now called "마스킹" (was "가리기").
- Print and OCR moved out of the "⋯" menu into the toolbar.
- The start screen no longer shows a row of disabled buttons.
- Removed duplicates: date/check marks live in "Insert" only, the second "split" button in page organize is gone, and
  settings now has a single "follow Windows theme" switch (light/dark is the sun/moon button).
- Fixed: the Save button could be cut off in a narrow window.

## 0.2.3 (2026-12-21)
- New red icon (document with a PDF band) so the app is easy to tell apart as a PDF program at small sizes.
- "Type text" button in the toolbar (and in the sign panel): click a spot on the page and type right there.
- Title bar: a separate sun/moon button switches light and dark; settings now has a gear icon (the old icon looked
  like a sun).
- Fixed: saving with "flatten form fields" could crash the app (the page was used after PDFium had closed it).

## 0.2.2 (2026-12-21)
- The environment check reads the Windows proxy settings through the Windows API instead of running reg.exe.

## 0.2.1 (2026-12-21)
- Removed the compatibility reader and the bundled python.exe. Files that a document-security product keeps
  encrypted can no longer be opened; ask your security team to register the app as an allowed program instead.
  Installing over an older version deletes its python folder.

## 0.2.0 (2026-12-19)
- OCR "Apply to this document": the recognized text is laid invisibly over the original pages, so text can be
  selected, copied and searched right away without exporting a new file (Windows OCR only, undoable, saved into
  the file when you save; pages that already have text are skipped; masked pages get no text layer).
- Pages: change paper size or scale (A3/A4/A5/B5/Letter/Legal or a percentage, content fitted and centered, new tab),
  split one page into regions (left/right, top/bottom, 2x2, 3x1..., right-to-left books, undoable), split by
  bookmarks/chapters (new mode in the split window), overlay or underlay another PDF page on every page or the first
  page, extract the images embedded in a document (PNG/JPG, identical images saved once, tiny ones skipped).
- Document management: view and edit document info (title, author, subject, keywords, creator), name the file after
  its title (also a "title" button in the save window), restrict printing/copying/editing with an owner password
  (AES-256, optional open password), remove all annotations. Saving no longer carries author/title over unless you
  put them in.
- Compare two documents: pages are aligned (inserted and removed pages are detected), changed pages list the added
  and removed words, and a picture marks what differs (red = only in A, green = only in B). Scans are compared by picture.
- Batch: apply watermark, page numbers, compression, hidden-element removal, annotation removal, form flattening,
  rotation, open password or permission limits to many files at once; results go to a folder as new files, names can
  follow the document title, and a failing file never stops the rest.

## 0.1.8 (2026-12-18)
- Fixed: dragging over text in the viewer did not select anything (so nothing could be copied), for every PDF
  including OCR results. An invisible editing layer sat on top of the text layer and swallowed the mouse; it now
  lets the mouse through while stamps, masks and signatures stay clickable.

## 0.1.7 (2026-12-18)
- Merge and "images to PDF" windows: drop files straight onto the list to add them, no "Add files" click needed.
  The list shows a dashed outline and a blue line where the files will go; they are inserted at the drop
  position. Only PDF and image files are accepted (images only for "images to PDF"); anything else is
  reported. Removing is unchanged: select a row and press Delete, or use the x button.

## 0.1.6 (2026-12-18)
- Company proxy: before the update check the app asks Windows (WinHTTP) which proxy to use for GitHub, so
  proxy auto-config scripts (PAC), proxy auto-detect and fixed proxies are followed like in the browser.
  Proxies that require a Windows login (407) are still not supported and are reported as such.
- Environment check: shows the proxy Windows resolved and tests `CONNECT github.com:443` through it
  (200 ok / 407 needs login / other reply). A blocked direct connection no longer counts as a problem when the
  proxy path works.
- "Copy request text for the security team" (failure dialog and Settings): program name, install path,
  helper path and version, ready to paste into an allow-list request for the document-security product.
- Personal-information finder: area codes in parentheses `(02) 123-4567`, 050 safe numbers, business
  registration numbers (check digit verified), driver's licence numbers, passport numbers, 15-digit cards and
  full-width digits. 050 numbers and cards are no longer reported as bank accounts.
- Viewer: thumbnails can be dragged to reorder pages. Text, date, check, signature and stamp from the signing
  panel are placed where you click (Enter = middle of what you see, Esc = cancel) instead of always in the middle.
- Toolbar button labels stay visible down to ~990 px wide (they used to disappear below 1180 px).

## 0.1.5 (2026-12-18)
- Compatibility read for document-security files. When the file read directly is not a PDF, the app now
  reads it through the bundled official Python (embeddable, `python\python.exe`) and uses only the returned
  bytes in memory. Some document-security products decrypt a file only for allowed programs; the old Python-based splitter
  worked for that reason. Nothing is written by Python, and a warning says the file was opened this way.
- The failure dialog names the document-security product it recognises (NASCA, Fasoo, MarkAny, Softcamp) and says why the
  compatibility read did not help (python.exe missing, blocked, or also given encrypted data).
- Environment check: new "compatibility read (python.exe)" items.
- Installer is about 10 MB larger because of the bundled Python.

## 0.1.4 (2026-12-18)
- Open failures now say why. A dialog shows the reason and a copyable diagnosis (file size, first bytes,
  `%PDF-` / `%%EOF` positions, engine error, repair steps) instead of a short toast. New codes:
  `NOT_PDF` (no PDF header anywhere: encrypted or another format), `QPDF_BLOCKED` (qpdf.exe could not
  be started, e.g. blocked by security software), `UNSUPPORTED_SECURITY`.
- Built-in repair without any external program: junk before the PDF header / after the last `%%EOF` is cut
  off and the file is retried before qpdf is used.
- Settings -> Troubleshooting -> "Environment check": tests that the PDF engine, qpdf, the temp folder and the
  data folder really work, and shows the app path to ask security staff to allow.
- Update failures show the whole cause chain instead of only "error sending request". The environment check also
  tests, step by step, where the route to GitHub stops (DNS, direct connection on port 443, Windows proxy / PAC
  settings) under "update" items, kept separate from the PDF-opening checks.
- The start-up window is sized to the monitor's work area (small laptop screens, 125% scaling) so the bottom
  of dialogs and the status bar are no longer pushed behind the taskbar. Minimum window height 600 -> 420.

## 0.1.3 (2026-12-18)
- New app icon: a PDF page with a green shield (everything stays on this PC). Source: docs/design/icon.svg.

## 0.1.2 (2026-12-18)
- Fix: pressing "Check for updates" while the startup check was still running reported "up to date".
  It now waits for the running check, and the update check has a 15 s timeout.
- The result shows how long the check took.

## 0.1.1 (2026-12-18)
- Fix: the window stayed blank for ~10 s after launch. Synchronous Tauri commands (OCR engine
  probe, pdfium/qpdf version probe, page operations) ran on the UI thread; they now run on a
  worker pool, and the UI draws its first screen before waiting for settings.
- Startup temp-file cleanup moved off the main thread.
- Fix: a PDF opened from Explorer / command line opened in two tabs once startup became fast
  (launch paths were delivered both by event and by `take_launch_paths`; only the latter remains).

## 0.1.0 (2026-12-18)
- UI: ported the approved mockup (viewer with virtualized continuous scroll, page organize with
  pointer-event drag/marquee, mask, sign, all-tools page, save/verify, split/merge/convert, OCR
  plan-confirm flow, settings, update button flow). Keyboard shortcuts use `event.code` so they
  work under Korean IME; WebView2 defaults (F5, Ctrl+P, ...) are replaced by app actions.
- Engine/API: `pages_reverse`, `overlay_clear`, mosaic mask color, interleaved merge,
  `allow_recent`, `drag-over` event, `update_download` split from `update_install`.
- First version: viewer, merge/split/rotate/delete/reorder/extract, crop, N-up,
  blank page detection, masking (safe image save with verification), signature/stamp/
  text/check/highlight overlays, local encrypted signature vault (Windows DPAPI),
  image to PDF and back, text export, password set/remove, hidden element inspection,
  watermark, page numbers, compression, scan adjustment, search, TOC, print, OCR
  (Windows built-in, local server, Claude API, Codex CLI), button-triggered updates.
