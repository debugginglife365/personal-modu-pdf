import 'dart:io';

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:modupdf_mobile/apple_theme.dart';
import 'package:modupdf_mobile/guard.dart';
import 'package:modupdf_mobile/edit/page_switch.dart';
import 'package:modupdf_mobile/save_screen.dart';
import 'package:modupdf_mobile/src/rust/api/doc.dart' as doc_api;
import 'package:modupdf_mobile/src/rust/api/edit.dart' as edit_api;
import 'package:modupdf_mobile/src/rust/api/ocr.dart';
import 'package:modupdf_mobile/target.dart';

Future<String?> openMask(BuildContext context, Target target) async {
  try {
    final doc = await target.open();
    if (!context.mounted) return null;
    return await Navigator.of(context).push<String>(MaterialPageRoute(builder: (_) => _MaskEditor(target, doc)));
  } catch (e) {
    if (context.mounted) {
      ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text('마스킹·보안 화면을 열지 못했습니다. $e')));
    }
    return null;
  }
}

String kindName(String kind) =>
    const {
      'rrn': '주민번호',
      'phone': '전화번호',
      'email': '이메일',
      'account': '계좌번호',
      'card': '카드번호',
      'biz': '사업자번호',
      'license': '면허번호',
      'passport': '여권번호',
    }[kind] ??
    '단어';

class _MaskEditor extends StatefulWidget {
  const _MaskEditor(this.target, this.doc);
  final Target target;
  final doc_api.PdfInfo doc;
  @override
  State<_MaskEditor> createState() => _MaskEditorState();
}

class _MaskEditorState extends State<_MaskEditor> {
  late int index = widget.target.page.clamp(0, widget.doc.pages.length - 1);
  doc_api.PdfPageInfo get page => widget.doc.pages[index];
  final shots = <int, Future<Uint8List>>{};
  bool applied = false;

  /// 최근 본 쪽 3장만 들고 있는다
  void trim() {
    while (shots.length > 3) {
      shots.remove(shots.keys.first);
    }
  }

  final candidates = <edit_api.MaskCandidate>[];
  final manualRects = <(int, Rect)>[];
  final selected = <BigInt>{};
  bool busy = false;
  bool drawing = false;
  Offset? drawStart;
  Rect? draft;
  final word = TextEditingController();

  @override
  void dispose() {
    word.dispose();
    doc_api.closePdf(doc: widget.doc.id);
    super.dispose();
  }

  Future<void> findPii() async {
    try {
      final r = await edit_api.findPii(
        doc: widget.doc.id,
        kinds: const ['rrn', 'phone', 'email', 'account', 'card', 'biz', 'license', 'passport'],
      );
      if (!mounted) return;
      setState(() {
        candidates
          ..clear()
          ..addAll(r.candidates);
        selected
          ..clear()
          ..addAll(r.candidates.map((x) => x.id));
      });
    } catch (e) {
      _say('개인정보를 찾지 못했습니다. $e');
    }
  }

  Future<void> findWord() async {
    final q = word.text.trim();
    if (q.isEmpty) {
      _say('찾아 가릴 단어를 입력하세요');
      return;
    }
    try {
      final r = await edit_api.findWords(doc: widget.doc.id, words: [q]);
      if (!mounted) return;
      setState(() {
        candidates
          ..clear()
          ..addAll(r.candidates);
        selected
          ..clear()
          ..addAll(r.candidates.map((x) => x.id));
      });
    } catch (e) {
      _say('단어를 찾지 못했습니다. $e');
    }
  }

  Future<void> manual() async {
    setState(() => drawing = !drawing);
  }

  void drawStartAt(DragStartDetails d) {
    if (!drawing) return;
    setState(() {
      drawStart = d.localPosition;
      draft = Rect.fromPoints(d.localPosition, d.localPosition);
    });
  }

  void drawUpdate(DragUpdateDetails d) {
    if (!drawing || drawStart == null) return;
    setState(() => draft = Rect.fromPoints(drawStart!, d.localPosition));
  }

  Future<void> drawEnd(DragEndDetails d, double w, double h) async {
    final r = draft;
    if (!drawing || r == null || r.width < 8 || r.height < 8) {
      setState(() {
        draft = null;
        drawStart = null;
      });
      return;
    }
    final n = Rect.fromLTWH(
      (r.left / w).clamp(0.0, 1.0),
      (r.top / h).clamp(0.0, 1.0),
      (r.width / w).clamp(.01, 1.0),
      (r.height / h).clamp(.01, 1.0),
    );
    try {
      await edit_api.addMask(
        doc: widget.doc.id,
        page: page.id,
        rect: edit_api.EditRect(x: n.left, y: n.top, w: n.width, h: n.height),
      );
      if (mounted) {
        setState(() {
          manualRects.add((index, n));
          draft = null;
          drawStart = null;
          drawing = false;
        });
      }
    } catch (e) {
      _say('가림 상자를 넣지 못했습니다. $e');
    }
  }

  Future<void> saveMasked() async {
    if (selected.isEmpty && manualRects.isEmpty && !applied) return _say('가릴 곳을 먼저 정하세요');
    // 저장을 취소하고 다시 눌러도 후보를 두 번 적용하지 않는다
    if (selected.isNotEmpty && !applied) {
      try {
        await edit_api.applyMasks(doc: widget.doc.id, candidateIds: selected.map((x) => x.toInt()).toList());
        applied = true;
      } catch (e) {
        return _say('가리지 못했습니다. $e');
      }
    }
    setState(() => busy = true);
    try {
      final path = await saveScreen(
        context,
        store: widget.target.store,
        suggestedName: '${widget.target.stem}_가림',
        write: (p) async {
          final v = await edit_api.saveEdit(
            doc: widget.doc.id,
            path: p,
            stripHidden: false,
            safe: true,
            decrypt: false,
          );
          if (!v.ok) {
            final f = File(p);
            if (f.existsSync()) f.deleteSync();
            throw Exception('저장한 파일에 가린 글자가 ${v.charsFound}개 남았습니다');
          }
        },
      );
      if (path != null && mounted) Navigator.pop(context, path);
    } catch (e) {
      _say('$e');
    }
    if (mounted) setState(() => busy = false);
  }

  Future<void> security({required bool decrypt, required bool strip}) async {
    String? password;
    var here = false;
    if (!strip) {
      final answer = await _password(decrypt);
      if (answer == null) return;
      (password, here) = answer;
    }
    if (!mounted) return;
    setState(() => busy = true);
    try {
      if (here) {
        await setPasswordInto(doc: widget.doc.id, path: widget.target.path, password: password);
        _say(decrypt ? '이 문서의 암호를 풀었습니다' : '이 문서에 암호를 걸었습니다');
        if (mounted) Navigator.pop(context, widget.target.path);
      } else {
        final suffix = decrypt
            ? '_해제'
            : strip
            ? '_정리'
            : '_암호';
        final path = await saveScreen(
          context,
          store: widget.target.store,
          suggestedName: '${widget.target.stem}$suffix',
          write: (p) async {
            await edit_api.saveEdit(
              doc: widget.doc.id,
              path: p,
              password: password,
              stripHidden: strip,
              safe: false,
              decrypt: decrypt,
            );
          },
        );
        if (path != null && mounted) Navigator.pop(context, path);
      }
    } catch (e) {
      _say('보안 파일을 저장하지 못했습니다. $e');
    }
    if (mounted) setState(() => busy = false);
  }

  /// 암호(해제면 null)와 "이 문서에 적용"을 골랐는지. 취소하면 null.
  Future<(String?, bool)?> _password(bool decrypt) {
    final first = TextEditingController(), again = TextEditingController();
    String? problem;
    return showDialog<(String?, bool)>(
      context: context,
      builder: (context) => StatefulBuilder(
        builder: (context, update) {
          void done(bool here) {
            if (!decrypt && (first.text.isEmpty || first.text != again.text)) {
              update(() => problem = first.text.isEmpty ? '암호를 입력하세요' : '두 암호가 다릅니다');
              return;
            }
            Navigator.pop(context, (decrypt ? null : first.text, here));
          }

          return AlertDialog(
            title: Text(decrypt ? '암호 해제' : '암호 설정'),
            content: decrypt
                ? const Text('암호 없이 열리게 합니다.')
                : Column(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      TextField(
                        controller: first,
                        obscureText: true,
                        autofocus: true,
                        decoration: const InputDecoration(labelText: '열기 암호'),
                      ),
                      const SizedBox(height: 8),
                      TextField(
                        controller: again,
                        obscureText: true,
                        decoration: InputDecoration(labelText: '한 번 더', errorText: problem),
                      ),
                    ],
                  ),
            actions: [
              TextButton(onPressed: () => Navigator.pop(context), child: const Text('취소')),
              TextButton(onPressed: () => done(false), child: const Text('새 파일로 저장')),
              FilledButton(onPressed: () => done(true), child: const Text('이 문서에 적용')),
            ],
          );
        },
      ),
    );
  }

  void _say(String text) {
    if (mounted) {
      ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(text)));
    }
  }

  @override
  Widget build(BuildContext context) {
    final c = AppleColors.of(context);
    return Guard(dirty: applied || manualRects.isNotEmpty || selected.isNotEmpty, child: screen(context, c));
  }

  Widget screen(BuildContext context, AppleColors c) {
    return Scaffold(
      appBar: AppBar(
        title: const Text('마스킹·보안'),
        actions: [
          IconButton(tooltip: '가리고 안전 저장', icon: const Icon(Icons.check_outlined), onPressed: busy ? null : saveMasked),
        ],
      ),
      body: SafeArea(
        child: LayoutBuilder(
          builder: (context, box) {
            final w = box.maxWidth - 24, h = w * page.height / page.width;
            return ListView(
              // 그리는 동안에는 화면이 같이 밀리지 않게
              physics: drawing ? const NeverScrollableScrollPhysics() : null,
              padding: const EdgeInsets.all(12),
              children: [
                if (widget.doc.pages.length > 1)
                  PageSwitch(
                    index,
                    widget.doc.pages.length,
                    (i) => setState(() {
                      index = i;
                      trim();
                    }),
                  ),
                SizedBox(
                  width: w,
                  height: h,
                  child: Stack(
                    children: [
                      Positioned.fill(
                        child: FutureBuilder<Uint8List>(
                          future: shots.putIfAbsent(
                            index,
                            () => doc_api.renderPage(
                              doc: widget.doc.id,
                              pageId: page.id,
                              width: (w * MediaQuery.devicePixelRatioOf(context)).round(),
                            ),
                          ),
                          builder: (_, s) => s.hasData
                              ? Image.memory(s.data!, fit: BoxFit.fill, gaplessPlayback: true)
                              : const Center(child: CircularProgressIndicator()),
                        ),
                      ),
                      for (final (_, r) in manualRects.where((m) => m.$1 == index))
                        Positioned(
                          left: r.left * w,
                          top: r.top * h,
                          width: r.width * w,
                          height: r.height * h,
                          child: const ColoredBox(color: Color(0xCC000000)),
                        ),
                      for (final x in candidates)
                        for (final r in x.rects)
                          if (selected.contains(x.id) && x.page == index)
                            Positioned(
                              left: r.x * w,
                              top: r.y * h,
                              width: r.w * w,
                              height: r.h * h,
                              child: ColoredBox(color: c.red.withValues(alpha: .35)),
                            ),
                      if (drawing)
                        Positioned.fill(
                          child: GestureDetector(
                            onPanStart: drawStartAt,
                            onPanUpdate: drawUpdate,
                            onPanEnd: (d) => drawEnd(d, w, h),
                            child: ColoredBox(color: c.blue.withValues(alpha: .04)),
                          ),
                        ),
                      if (draft != null)
                        Positioned(
                          left: draft!.left,
                          top: draft!.top,
                          width: draft!.width,
                          height: draft!.height,
                          child: DecoratedBox(
                            decoration: BoxDecoration(
                              color: c.text.withValues(alpha: .35),
                              border: Border.all(color: c.blue, width: 2),
                            ),
                          ),
                        ),
                    ],
                  ),
                ),
                const SizedBox(height: 12),
                Row(
                  children: [
                    Expanded(
                      child: FilledButton.icon(
                        onPressed: busy ? null : findPii,
                        icon: const Icon(Icons.search_outlined),
                        label: const Text('개인정보 자동 찾기'),
                      ),
                    ),
                    const SizedBox(width: 8),
                    OutlinedButton.icon(
                      onPressed: busy ? null : manual,
                      icon: const Icon(Icons.crop_square_outlined),
                      label: Text(drawing ? '그리기 끝내기' : '손으로 가리기'),
                    ),
                  ],
                ),
                const SizedBox(height: 8),
                Row(
                  children: [
                    Expanded(
                      child: TextField(
                        controller: word,
                        decoration: const InputDecoration(
                          labelText: '단어로 찾기',
                          prefixIcon: Icon(Icons.manage_search_outlined),
                        ),
                      ),
                    ),
                    IconButton(
                      tooltip: '찾기',
                      onPressed: busy ? null : findWord,
                      icon: const Icon(Icons.search_outlined),
                    ),
                  ],
                ),
                if (candidates.isNotEmpty) ...[
                  const SizedBox(height: 8),
                  Text('개인정보 후보 ${candidates.length}건', style: const TextStyle(fontWeight: FontWeight.w600)),
                  for (final x in candidates)
                    CheckboxListTile(
                      value: selected.contains(x.id),
                      onChanged: (v) => setState(() => v == true ? selected.add(x.id) : selected.remove(x.id)),
                      title: Text('${x.page + 1}쪽 · ${kindName(x.kind)} · ${x.preview}'),
                      dense: true,
                      controlAffinity: ListTileControlAffinity.leading,
                    ),
                ],
                const SizedBox(height: 16),
                Card(
                  child: Padding(
                    padding: const EdgeInsets.all(12),
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      children: [
                        const Text('보안 저장', style: TextStyle(fontWeight: FontWeight.w700)),
                        const SizedBox(height: 8),
                        OutlinedButton.icon(
                          onPressed: busy ? null : () => security(decrypt: false, strip: false),
                          icon: const Icon(Icons.lock_outline),
                          label: const Text('암호 설정'),
                        ),
                        OutlinedButton.icon(
                          onPressed: busy || widget.target.password == null
                              ? null
                              : () => security(decrypt: true, strip: false),
                          icon: const Icon(Icons.lock_open_outlined),
                          label: const Text('암호 해제'),
                        ),
                        OutlinedButton.icon(
                          onPressed: busy ? null : () => security(decrypt: false, strip: true),
                          icon: const Icon(Icons.cleaning_services_outlined),
                          label: const Text('숨은 정보 제거'),
                        ),
                      ],
                    ),
                  ),
                ),
              ],
            );
          },
        ),
      ),
    );
  }
}
