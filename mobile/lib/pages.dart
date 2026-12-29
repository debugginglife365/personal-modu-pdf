import 'dart:typed_data';

import 'package:flutter_rust_bridge/flutter_rust_bridge_for_generated.dart' show Uint64List;
import 'package:material_ui/material_ui.dart';
import 'package:modupdf_mobile/apple_theme.dart';
import 'package:modupdf_mobile/save_screen.dart';
import 'package:modupdf_mobile/src/rust/api/doc.dart';
import 'package:modupdf_mobile/src/rust/api/extra.dart';
import 'package:modupdf_mobile/src/rust/api/save.dart';
import 'package:modupdf_mobile/src/rust/api/tools.dart';
import 'package:modupdf_mobile/target.dart';

/// 쪽 정리(시안 6): 고르기, 길게 눌러 순서 바꾸기, 회전, 삭제, 고른 쪽만 저장.
Future<String?> openPages(BuildContext context, Target target) =>
    Navigator.of(context).push<String>(MaterialPageRoute(builder: (_) => _PagesScreen(target)));

class _PagesScreen extends StatefulWidget {
  const _PagesScreen(this.target);
  final Target target;

  @override
  State<_PagesScreen> createState() => _PagesScreenState();
}

class _PagesScreenState extends State<_PagesScreen> {
  int? doc;
  List<PdfPageInfo> pages = [];
  final selected = <BigInt>{};
  final thumbs = <String, Future<List<int>>>{};

  @override
  void initState() {
    super.initState();
    widget.target.open().then(
      (d) {
        if (!mounted) return closePdf(doc: d.id);
        setState(() {
          doc = d.id;
          pages = d.pages;
        });
      },
      onError: (Object e) {
        if (mounted) say('$e');
      },
    );
  }

  @override
  void dispose() {
    if (doc != null) closePdf(doc: doc!);
    super.dispose();
  }

  void say(String text) => ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(text)));

  Future<void> change(Future<List<PdfPageInfo>> Function() work) async {
    try {
      final next = await work();
      if (mounted) {
        setState(() {
          pages = next;
          selected.retainAll(next.map((p) => p.id));
        });
      }
    } catch (e) {
      if (mounted) say('$e');
    }
  }

  Uint64List ids() => Uint64List.fromList([
    for (final p in pages)
      if (selected.contains(p.id)) p.id,
  ]);

  Future<void> save({required bool onlySelected}) async {
    final path = await saveScreen(
      context,
      store: widget.target.store,
      suggestedName: '${widget.target.stem}_${onlySelected ? '선택' : '정리'}',
      write: (path) => onlySelected ? saveSelected(doc: doc!, ids: ids(), path: path) : savePdf(doc: doc!, path: path),
    );
    if (path != null && mounted) Navigator.pop(context, path);
  }

  Future<void> more(String what) async {
    if (what == 'copy') return change(() => duplicatePages(doc: doc!, ids: ids()));
    if (what == 'reverse') return change(() => reversePages(doc: doc!));
    if (what == 'blank') {
      // 고른 쪽 앞에, 고른 것이 없으면 맨 뒤에
      final before = selected.isEmpty ? null : ids().first;
      return change(() => insertBlank(doc: doc!, before: before, like: before ?? pages.last.id));
    }
    final blank = await blankPages(doc: doc!);
    if (!mounted) return;
    if (blank.isEmpty) return say('빈 쪽이 없습니다');
    setState(
      () => selected
        ..clear()
        ..addAll(blank),
    );
    say('빈 쪽 ${blank.length}개를 골랐습니다. 확인하고 삭제를 누르세요.');
  }

  Widget thumb(int i) {
    final c = AppleColors.of(context);
    final p = pages[i];
    final on = selected.contains(p.id);
    // 돌리면 가로세로가 바뀌므로 열쇠에 넣는다
    // 최근에 본 90쪽까지만 들고 있는다
    while (thumbs.length > 90) {
      thumbs.remove(thumbs.keys.first);
    }
    final image = thumbs.putIfAbsent(
      '${p.id} ${p.width}x${p.height}',
      () => renderPage(doc: doc!, pageId: p.id, width: 300),
    );
    final card = Container(
      padding: const EdgeInsets.all(6),
      decoration: BoxDecoration(
        color: c.card,
        borderRadius: BorderRadius.circular(14),
        border: Border.all(color: on ? c.blue : c.line, width: on ? 3 : 1),
      ),
      child: Column(
        children: [
          Expanded(
            child: FutureBuilder<List<int>>(
              future: image,
              builder: (_, s) => s.hasData
                  ? Image.memory(Uint8List.fromList(s.data!), fit: BoxFit.contain)
                  : const Center(child: CircularProgressIndicator()),
            ),
          ),
          Text('${i + 1}', style: TextStyle(color: c.sub, fontSize: 12)),
        ],
      ),
    );
    return DragTarget<BigInt>(
      onWillAcceptWithDetails: (d) => d.data != p.id,
      onAcceptWithDetails: (d) {
        final from = pages.indexWhere((x) => x.id == d.data);
        // 뒤로 끌면 놓은 쪽의 뒤에, 앞으로 끌면 앞에 둔다
        final before = from < i ? (i + 1 < pages.length ? pages[i + 1].id : null) : p.id;
        change(() => movePages(doc: doc!, ids: Uint64List.fromList([d.data]), before: before));
      },
      builder: (context, over, _) => LongPressDraggable<BigInt>(
        data: p.id,
        feedback: SizedBox(
          width: 100,
          height: 140,
          child: Material(color: Colors.transparent, child: card),
        ),
        childWhenDragging: Opacity(opacity: .3, child: card),
        child: GestureDetector(
          onTap: () => setState(() => on ? selected.remove(p.id) : selected.add(p.id)),
          child: card,
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final c = AppleColors.of(context);
    Widget action(IconData icon, String label, VoidCallback? run) => Expanded(
      child: TextButton(
        onPressed: run,
        child: Column(mainAxisSize: MainAxisSize.min, children: [Icon(icon), Text(label)]),
      ),
    );
    final any = selected.isNotEmpty;
    return Scaffold(
      appBar: AppBar(
        title: Text(
          any ? '${selected.length}쪽 선택' : '쪽 정리',
          style: TextStyle(fontFamily: appleFont, fontSize: 18, fontWeight: FontWeight.w700, color: c.text),
        ),
        actions: [
          IconButton(
            tooltip: '되돌리기',
            icon: const Icon(Icons.undo),
            onPressed: doc == null ? null : () => change(() => undoChange(doc: doc!)),
          ),
          PopupMenuButton<String>(
            tooltip: '더 보기',
            enabled: doc != null,
            onSelected: more,
            itemBuilder: (_) => [
              PopupMenuItem(value: 'copy', enabled: selected.isNotEmpty, child: const Text('고른 쪽 복제')),
              const PopupMenuItem(value: 'blank', child: Text('빈 쪽 넣기')),
              const PopupMenuItem(value: 'reverse', child: Text('순서 거꾸로')),
              const PopupMenuItem(value: 'empty', child: Text('빈 쪽 찾아 고르기')),
            ],
          ),
          IconButton(
            tooltip: '전체 선택·해제',
            icon: const Icon(Icons.select_all),
            onPressed: () => setState(
              () => selected.length == pages.length ? selected.clear() : selected.addAll(pages.map((p) => p.id)),
            ),
          ),
          IconButton(
            tooltip: '저장',
            icon: const Icon(Icons.check),
            onPressed: doc == null ? null : () => save(onlySelected: false),
          ),
        ],
      ),
      body: SafeArea(
        child: Column(
          children: [
            Padding(
              padding: const EdgeInsets.fromLTRB(16, 8, 16, 0),
              child: Text('눌러서 고르고, 길게 눌러 순서를 바꿉니다.', style: TextStyle(color: c.sub, fontSize: 13)),
            ),
            Expanded(
              child: GridView.builder(
                padding: const EdgeInsets.all(12),
                gridDelegate: const SliverGridDelegateWithFixedCrossAxisCount(
                  crossAxisCount: 3,
                  childAspectRatio: .68,
                  crossAxisSpacing: 8,
                  mainAxisSpacing: 8,
                ),
                itemCount: pages.length,
                itemBuilder: (_, i) => thumb(i),
              ),
            ),
            Row(
              children: [
                action(Icons.rotate_right, '회전', any ? () => change(() => rotatePages(doc: doc!, ids: ids())) : null),
                action(Icons.delete_outline, '삭제', any ? () => change(() => deletePages(doc: doc!, ids: ids())) : null),
                action(Icons.file_copy_outlined, '고른 쪽만 저장', any ? () => save(onlySelected: true) : null),
              ],
            ),
          ],
        ),
      ),
    );
  }
}
