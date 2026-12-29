import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:modupdf_mobile/apple_theme.dart';
import 'package:modupdf_mobile/guard.dart';
import 'package:modupdf_mobile/edit/page_switch.dart';
import 'package:modupdf_mobile/save_screen.dart';
import 'package:modupdf_mobile/src/rust/api/doc.dart' as doc_api;
import 'package:modupdf_mobile/src/rust/api/edit.dart' as edit_api;
import 'package:modupdf_mobile/store.dart';
import 'package:modupdf_mobile/target.dart';

Future<String?> openSign(BuildContext context, Target target) async {
  try {
    final doc = await target.open();
    if (!context.mounted) return null;
    return await Navigator.of(context).push<String>(MaterialPageRoute(builder: (_) => _SignEditor(target, doc)));
  } catch (e) {
    if (context.mounted) {
      ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text('서명·글자 화면을 열지 못했습니다. $e')));
    }
    return null;
  }
}

String savedName(File f) {
  final t = f.lastModifiedSync();
  return '${t.month}월 ${t.day}일 ${t.hour}:${t.minute.toString().padLeft(2, '0')}에 만든 서명';
}

class _Item {
  _Item(this.page, this.id, this.rect, this.kind, {this.text, this.bytes});
  final int page;
  BigInt id;
  Rect rect;
  final String kind;
  String? text;
  final Uint8List? bytes;
}

class _SignEditor extends StatefulWidget {
  const _SignEditor(this.target, this.doc);
  final Target target;
  final doc_api.PdfInfo doc;
  @override
  State<_SignEditor> createState() => _SignEditorState();
}

class _SignEditorState extends State<_SignEditor> {
  final items = <_Item>[];
  late int index = widget.target.page.clamp(0, widget.doc.pages.length - 1);
  doc_api.PdfPageInfo get page => widget.doc.pages[index];
  final shots = <int, Future<Uint8List>>{};
  bool busy = false;

  @override
  void dispose() {
    doc_api.closePdf(doc: widget.doc.id);
    super.dispose();
  }

  Future<void> add(String kind) async {
    if (kind == 'text') {
      final text = await _textDialog();
      if (text == null || text.trim().isEmpty || !mounted) return;
      final r = const Rect.fromLTWH(.28, .42, .42, .08);
      final id = await edit_api.addText(
        doc: widget.doc.id,
        page: page.id,
        rect: _rect(r),
        text: text.trim(),
        fontSize: 16,
        bold: false,
      );
      setState(() => items.add(_Item(index, id, r, kind, text: text.trim())));
    } else if (kind == 'highlight') {
      const r = Rect.fromLTWH(.15, .3, .5, .026);
      final id = await edit_api.addHighlight(doc: widget.doc.id, page: page.id, rect: _rect(r));
      setState(() => items.add(_Item(index, id, r, kind)));
    } else if (kind == 'check') {
      final r = const Rect.fromLTWH(.45, .45, .1, .1);
      final id = await edit_api.addCheck(doc: widget.doc.id, page: page.id, rect: _rect(r));
      setState(() => items.add(_Item(index, id, r, kind)));
    } else if (kind == 'stamp') {
      final bytes = await native.invokeMethod<Uint8List>('pickImage');
      if (bytes != null && mounted) await _addImage(bytes, kind);
    } else {
      final bytes = await _signatureChooser();
      if (bytes != null && mounted) await _addImage(bytes, 'signature');
    }
  }

  Future<void> _addImage(Uint8List bytes, String kind) async {
    final image = await edit_api.registerImage(doc: widget.doc.id, bytes: bytes);
    if (!mounted) return;
    final width = kind == 'stamp' ? .22 : .4;
    final height = (width * page.width / page.height * image.height / image.width).clamp(.03, .5);
    final r = Rect.fromLTWH(.3, .4, width, height);
    final id = await edit_api.addImage(
      doc: widget.doc.id,
      page: page.id,
      rect: _rect(r),
      imageId: image.imageId,
      kind: kind == 'stamp' ? 'stamp' : 'signature',
    );
    if (!mounted) return;
    setState(() => items.add(_Item(index, id, r, kind, bytes: image.png)));
  }

  edit_api.EditRect _rect(Rect r) => edit_api.EditRect(x: r.left, y: r.top, w: r.width, h: r.height);

  Future<String?> _textDialog([String initial = '']) async {
    final c = TextEditingController(text: initial);
    final value = await showDialog<String>(
      context: context,
      builder: (_) => AlertDialog(
        title: const Text('글자 넣기'),
        content: TextField(
          controller: c,
          autofocus: true,
          decoration: const InputDecoration(labelText: '글자'),
        ),
        actions: [
          TextButton(onPressed: () => Navigator.pop(context), child: const Text('취소')),
          FilledButton(onPressed: () => Navigator.pop(context, c.text), child: const Text('넣기')),
        ],
      ),
    );
    return value;
  }

  Future<Uint8List?> _signatureChooser() async {
    final dir = Directory('${widget.target.store.docsDir}/signatures');
    final saved = dir.existsSync() ? dir.listSync().whereType<File>().toList() : <File>[];
    return showModalBottomSheet<Uint8List>(
      context: context,
      builder: (_) => SafeArea(
        child: ListView(
          shrinkWrap: true,
          padding: const EdgeInsets.all(16),
          children: [
            ListTile(
              leading: const Icon(Icons.draw_outlined),
              title: const Text('손으로 그리기'),
              onTap: () async {
                final b = await Navigator.push<Uint8List>(context, MaterialPageRoute(builder: (_) => const _Pad()));
                if (b != null) await saveSignature(b);
                if (context.mounted) Navigator.pop(context, b);
              },
            ),
            ListTile(
              leading: const Icon(Icons.photo_library_outlined),
              title: const Text('사진에서 고르기'),
              onTap: () async {
                final b = await native.invokeMethod<Uint8List>('pickImage');
                if (b != null) await saveSignature(b);
                if (context.mounted) Navigator.pop(context, b);
              },
            ),
            if (saved.isNotEmpty) const Padding(padding: EdgeInsets.only(top: 12), child: Text('저장한 서명')),
            for (final f in saved)
              ListTile(
                leading: const Icon(Icons.history_outlined),
                title: Text(savedName(f)),
                trailing: IconButton(
                  tooltip: '저장한 서명 지우기',
                  icon: const Icon(Icons.close),
                  onPressed: () {
                    f.deleteSync();
                    Navigator.pop(context);
                  },
                ),
                onTap: () async {
                  final b = await native.invokeMethod<Uint8List>('unseal', await f.readAsBytes());
                  if (context.mounted) Navigator.pop(context, b);
                },
              ),
          ],
        ),
      ),
    );
  }

  Future<void> saveSignature(Uint8List bytes) async {
    final dir = Directory('${widget.target.store.docsDir}/signatures')..createSync(recursive: true);
    final sealed = await native.invokeMethod<Uint8List>('seal', bytes);
    if (sealed != null) {
      File('${dir.path}/서명_${DateTime.now().millisecondsSinceEpoch}.sealed').writeAsBytesSync(sealed);
    }
  }

  Future<void> save() async {
    setState(() => busy = true);
    try {
      final path = await saveScreen(
        context,
        store: widget.target.store,
        suggestedName: '${widget.target.stem}_서명',
        write: (p) => edit_api.saveEdit(doc: widget.doc.id, path: p, stripHidden: false, safe: false, decrypt: false),
      );
      if (path != null && mounted) Navigator.pop(context, path);
    } catch (e) {
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text('저장하지 못했습니다. $e')));
      }
    }
    if (mounted) setState(() => busy = false);
  }

  @override
  Widget build(BuildContext context) {
    final c = AppleColors.of(context);
    return Guard(dirty: items.isNotEmpty, child: screen(context, c));
  }

  Widget screen(BuildContext context, AppleColors c) {
    return Scaffold(
      appBar: AppBar(
        title: const Text('서명·글자'),
        actions: [
          IconButton(
            tooltip: '마지막에 넣은 것 빼기',
            icon: const Icon(Icons.undo),
            onPressed: items.isEmpty
                ? null
                : () async {
                    final last = items.last;
                    await edit_api.removeOverlay(
                      doc: widget.doc.id,
                      page: widget.doc.pages[last.page].id,
                      overlayId: last.id,
                    );
                    if (mounted) setState(() => items.remove(last));
                  },
          ),
          IconButton(tooltip: '저장', icon: const Icon(Icons.check_outlined), onPressed: busy ? null : save),
        ],
      ),
      body: SafeArea(
        child: LayoutBuilder(
          builder: (context, box) {
            final w = box.maxWidth - 24, h = w * page.height / page.width;
            return SingleChildScrollView(
              // 끌어 옮길 때 화면이 같이 밀리지 않게
              physics: items.isEmpty ? null : const NeverScrollableScrollPhysics(),
              padding: const EdgeInsets.all(12),
              child: Column(
                children: [
                  if (widget.doc.pages.length > 1)
                    PageSwitch(
                      index,
                      widget.doc.pages.length,
                      (i) => setState(() {
                        index = i;
                        while (shots.length > 3) {
                          shots.remove(shots.keys.first);
                        }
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
                        for (final item in items.where((x) => x.page == index)) _item(item, w, h, c),
                      ],
                    ),
                  ),
                  const SizedBox(height: 8),
                  const Text('끌어서 옮기고 모서리로 크기를 바꿉니다. 글자는 눌러 고치고, 길게 눌러 지웁니다.', style: TextStyle(fontSize: 12)),
                  const SizedBox(height: 8),
                  Row(
                    mainAxisAlignment: MainAxisAlignment.spaceAround,
                    children: [
                      _tool(Icons.draw_outlined, '서명', () => add('signature')),
                      _tool(Icons.photo_library_outlined, '도장', () => add('stamp')),
                      _tool(Icons.text_fields_outlined, '글자', () => add('text')),
                      _tool(Icons.check_outlined, '체크', () => add('check')),
                      _tool(Icons.border_color_outlined, '형광펜', () => add('highlight')),
                    ],
                  ),
                ],
              ),
            );
          },
        ),
      ),
    );
  }

  Widget _tool(IconData icon, String label, VoidCallback tap) => Column(
    children: [
      IconButton(tooltip: label, icon: Icon(icon), onPressed: tap),
      Text(label, style: const TextStyle(fontSize: 12)),
    ],
  );
  Widget _item(_Item item, double w, double h, AppleColors c) => Positioned(
    left: item.rect.left * w,
    top: item.rect.top * h,
    width: item.rect.width * w,
    height: item.rect.height * h,
    child: GestureDetector(
      onPanUpdate: (d) => _move(item, d, w, h),
      onPanEnd: (_) => _commit(item),
      onTap: item.kind == 'text'
          ? () async {
              final value = await _textDialog(item.text ?? '');
              if (value == null || value.trim().isEmpty) return;
              await edit_api.setText(
                doc: widget.doc.id,
                page: widget.doc.pages[item.page].id,
                overlayId: item.id,
                text: value.trim(),
              );
              if (mounted) setState(() => item.text = value.trim());
            }
          : null,
      onLongPress: () async {
        await edit_api.removeOverlay(doc: widget.doc.id, page: widget.doc.pages[item.page].id, overlayId: item.id);
        if (mounted) setState(() => items.remove(item));
      },
      child: Stack(
        fit: StackFit.expand,
        children: [
          if (item.kind == 'highlight')
            const ColoredBox(color: Color(0x66FFE600))
          else if (item.bytes != null)
            Image.memory(item.bytes!, fit: BoxFit.contain)
          else if (item.kind == 'check')
            const FittedBox(child: Icon(Icons.check, color: Colors.black, size: 72))
          else
            Align(
              alignment: Alignment.topLeft,
              child: Text(
                item.text ?? '',
                style: TextStyle(color: Colors.black, fontSize: 16 * w / page.width, fontWeight: FontWeight.w500),
              ),
            ),
          Positioned(
            right: -4,
            bottom: -4,
            child: GestureDetector(
              onPanUpdate: (d) => _resize(item, d, w, h),
              onPanEnd: (_) => _commit(item),
              child: Icon(Icons.open_in_full, size: 18, color: c.blue),
            ),
          ),
        ],
      ),
    ),
  );
  void _move(_Item item, DragUpdateDetails d, double w, double h) =>
      _setRect(item, item.rect.translate(d.delta.dx / w, d.delta.dy / h));
  void _resize(_Item item, DragUpdateDetails d, double w, double h) => _setRect(
    item,
    Rect.fromLTWH(
      item.rect.left,
      item.rect.top,
      (item.rect.width + d.delta.dx / w).clamp(.04, 1.0 - item.rect.left),
      (item.rect.height + d.delta.dy / h).clamp(.04, 1.0 - item.rect.top),
    ),
  );
  void _setRect(_Item item, Rect r) {
    final next = Rect.fromLTWH(r.left.clamp(0.0, 1.0 - r.width), r.top.clamp(0.0, 1.0 - r.height), r.width, r.height);
    setState(() => item.rect = next);
  }

  /// 끄는 동안에는 화면만 바꾸고, 손을 뗄 때 마지막 위치 하나만 문서에 적는다
  Future<void> _commit(_Item item) async {
    try {
      await edit_api.updateOverlay(
        doc: widget.doc.id,
        page: widget.doc.pages[item.page].id,
        overlayId: item.id,
        rect: _rect(item.rect),
      );
    } catch (e) {
      if (mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text('옮긴 위치를 적지 못했습니다. $e')));
    }
  }
}

class _Pad extends StatefulWidget {
  const _Pad();
  @override
  State<_Pad> createState() => _PadState();
}

class _PadState extends State<_Pad> {
  final key = GlobalKey();
  final points = <Offset>[];
  Future<void> done() async {
    final boundary = key.currentContext!.findRenderObject()! as RenderRepaintBoundary;
    final image = await boundary.toImage(pixelRatio: 3);
    final data = await image.toByteData(format: ui.ImageByteFormat.png);
    if (mounted) Navigator.pop(context, data?.buffer.asUint8List());
  }

  @override
  Widget build(BuildContext context) => Scaffold(
    appBar: AppBar(
      title: const Text('서명 그리기'),
      actions: [
        IconButton(tooltip: '지우기', icon: const Icon(Icons.delete_outline), onPressed: () => setState(points.clear)),
        IconButton(tooltip: '사용', icon: const Icon(Icons.check_outlined), onPressed: done),
      ],
    ),
    body: Center(
      child: RepaintBoundary(
        key: key,
        child: GestureDetector(
          onPanUpdate: (d) => setState(() => points.add(d.localPosition)),
          onPanEnd: (_) => points.add(Offset.infinite),
          child: CustomPaint(size: const Size(320, 180), painter: _Ink(points)),
        ),
      ),
    ),
  );
}

class _Ink extends CustomPainter {
  _Ink(this.points);
  final List<Offset> points;
  @override
  void paint(Canvas c, Size s) {
    c.drawRect(Offset.zero & s, Paint()..color = const Color(0xFFFFFFFF));
    final p = Paint()
      ..color = const Color(0xFF1C1C1E)
      ..strokeWidth = 3
      ..strokeCap = StrokeCap.round;
    for (var i = 1; i < points.length; i++) {
      if (points[i - 1] != Offset.infinite && points[i] != Offset.infinite) {
        c.drawLine(points[i - 1], points[i], p);
      }
    }
  }

  @override
  bool shouldRepaint(_Ink old) => true;
}
