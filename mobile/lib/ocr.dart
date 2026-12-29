import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:modupdf_mobile/apple_theme.dart';
import 'package:modupdf_mobile/save_screen.dart';
import 'package:modupdf_mobile/server.dart';
import 'package:modupdf_mobile/src/rust/api/doc.dart';
import 'package:modupdf_mobile/src/rust/api/ocr.dart';
import 'package:modupdf_mobile/src/rust/api/save.dart';
import 'package:modupdf_mobile/store.dart';
import 'package:modupdf_mobile/target.dart';

/// 글자가 없는 쪽을 인식해 검색·복사되는 새 PDF 로 저장한다.
class OcrScreen extends StatefulWidget {
  const OcrScreen(this.target, {super.key});
  final Target target;

  @override
  State<OcrScreen> createState() => _OcrScreenState();
}

class _OcrScreenState extends State<OcrScreen> {
  PdfInfo? doc;
  Server? server;
  List<BigInt> todo = [];

  /// 보고 있던 쪽에 글자가 없으면 그 쪽만 고를 수 있다
  BigInt? get current {
    final d = doc;
    if (d == null || widget.target.page >= d.pages.length) return null;
    final id = d.pages[widget.target.page].id;
    return todo.contains(id) ? id : null;
  }

  List<BigInt> get chosen => onlyThisPage && current != null ? [current!] : todo;
  final texts = <String>[];
  bool precise = false, running = false, done = false, onlyThisPage = false;
  int count = 0;
  String? error;

  @override
  void initState() {
    super.initState();
    load();
  }

  Future<void> load() async {
    PdfInfo? opened;
    try {
      opened = await widget.target.open();
      final blank = await pagesWithoutText(doc: opened.id);
      final s = serverEnabled ? await Server.load(widget.target.store) : null;
      if (!mounted) {
        await closePdf(doc: opened.id);
        return;
      }
      setState(() {
        doc = opened;
        todo = blank;
        server = s;
      });
    } catch (e) {
      if (opened != null && doc == null) await closePdf(doc: opened.id);
      if (mounted) setState(() => error = '$e');
    }
  }

  @override
  void dispose() {
    if (doc != null) closePdf(doc: doc!.id);
    super.dispose();
  }

  Future<void> start() async {
    setState(() {
      running = true;
      error = null;
      texts.clear();
      count = 0;
    });
    try {
      final pages = <OcrPage>[];
      for (final id in chosen) {
        final jpeg = await renderPage(doc: doc!.id, pageId: id, width: 2000);
        final lines = precise
            ? await server!.ocr(jpeg)
            : (await native.invokeMethod<List<Object?>>('ocr', jpeg))!.map((e) => (e as List).cast<Object>()).toList();
        if (!mounted) return;
        texts.add([for (final l in lines) l[0] as String].join('\n'));
        pages.add(
          OcrPage(
            pageId: id,
            lines: [
              for (final l in lines)
                OcrLine(
                  text: l[0] as String,
                  x: (l[1] as num).toDouble(),
                  y: (l[2] as num).toDouble(),
                  w: (l[3] as num).toDouble(),
                  h: (l[4] as num).toDouble(),
                ),
            ],
          ),
        );
        setState(() => count++);
      }
      if (texts.every((t) => t.isEmpty)) throw ServerError('읽을 글자를 찾지 못했습니다');
      await applyOcr(doc: doc!.id, pages: pages);
      if (mounted) setState(() => done = true);
    } catch (e) {
      if (mounted) setState(() => error = e is PlatformException ? e.message : '$e');
    }
    if (mounted) setState(() => running = false);
  }

  /// PC판의 "이 문서에 적용": 보던 문서에서 바로 검색·복사가 되게 한다
  Future<void> applyHere() async {
    setState(() => running = true);
    try {
      await writeOcrInto(doc: doc!.id, path: widget.target.path, password: widget.target.password);
      if (mounted) Navigator.pop(context, widget.target.path);
    } catch (e) {
      if (mounted) {
        setState(() {
          running = false;
          error = '적용하지 못했습니다. $e';
        });
      }
    }
  }

  Future<void> save() async {
    final path = await saveScreen(
      context,
      store: widget.target.store,
      suggestedName: '${widget.target.stem}_OCR',
      write: (path) => savePdf(doc: doc!.id, path: path),
    );
    if (path != null && mounted) Navigator.pop(context, path);
  }

  @override
  Widget build(BuildContext context) {
    final c = AppleColors.of(context);
    final all = texts.where((t) => t.isNotEmpty).join('\n\n');
    return PopScope(
      // 인식 중에 나가면 닫힌 문서에 작업이 이어진다
      canPop: !running,
      onPopInvokedWithResult: (didPop, _) {
        if (!didPop) {
          ScaffoldMessenger.of(context).showSnackBar(const SnackBar(content: Text('글자를 읽는 중입니다. 잠시만 기다려 주세요')));
        }
      },
      child: Scaffold(
        appBar: AppBar(title: const Text('글자 인식(OCR)')),
        body: SafeArea(
          child: Padding(
            padding: const EdgeInsets.all(16),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                if (doc == null && error == null) const LinearProgressIndicator(),
                if (error != null) Text(error!, style: TextStyle(color: c.red)),
                if (doc != null && todo.isEmpty) const Text('모든 쪽에 이미 글자가 있어 검색과 복사가 됩니다.'),
                if (doc != null && todo.isNotEmpty && !done) ...[
                  Text('글자가 없는 쪽이 ${todo.length}쪽 있습니다.'),
                  const SizedBox(height: 12),
                  if (current != null && todo.length > 1) ...[
                    SegmentedButton<bool>(
                      showSelectedIcon: false,
                      segments: [
                        ButtonSegment(value: false, label: Text('전체 ${todo.length}쪽')),
                        ButtonSegment(value: true, label: Text('지금 ${widget.target.page + 1}쪽만')),
                      ],
                      selected: {onlyThisPage},
                      onSelectionChanged: running ? null : (v) => setState(() => onlyThisPage = v.first),
                    ),
                    const SizedBox(height: 8),
                  ],
                  if (server?.role != null)
                    SegmentedButton<bool>(
                      showSelectedIcon: false,
                      segments: const [
                        ButtonSegment(value: false, label: Text('휴대폰에서')),
                        ButtonSegment(value: true, label: Text('서버 정밀')),
                      ],
                      selected: {precise},
                      onSelectionChanged: running ? null : (v) => setState(() => precise = v.first),
                    ),
                  const SizedBox(height: 8),
                  Text(
                    precise ? '쪽 그림이 서버로 전송됩니다. 쪽당 10초 안팎 걸립니다.' : '문서가 휴대폰 밖으로 나가지 않습니다.',
                    style: TextStyle(color: c.sub, fontSize: 13),
                  ),
                  const SizedBox(height: 12),
                  if (running) ...[
                    LinearProgressIndicator(value: count / chosen.length),
                    const SizedBox(height: 8),
                    Text('$count / ${chosen.length}쪽'),
                  ] else
                    FilledButton(onPressed: start, child: const Text('인식 시작')),
                ],
                if (done) ...[
                  Expanded(
                    child: Card(
                      child: SingleChildScrollView(padding: const EdgeInsets.all(14), child: SelectableText(all)),
                    ),
                  ),
                  const SizedBox(height: 8),
                  FilledButton(onPressed: running ? null : applyHere, child: const Text('이 문서에 적용')),
                  const SizedBox(height: 8),
                  OutlinedButton(onPressed: running ? null : save, child: const Text('검색되는 새 PDF로 저장')),
                  const SizedBox(height: 8),
                  OutlinedButton(
                    onPressed: () {
                      Clipboard.setData(ClipboardData(text: all));
                      ScaffoldMessenger.of(context).showSnackBar(const SnackBar(content: Text('글자를 복사했습니다')));
                    },
                    child: const Text('글자 전체 복사'),
                  ),
                ],
              ],
            ),
          ),
        ),
      ),
    );
  }
}
