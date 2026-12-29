import 'dart:async';

import 'package:flutter_rust_bridge/flutter_rust_bridge_for_generated.dart' show Uint64List;
import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:modupdf_mobile/apple_theme.dart';
import 'package:modupdf_mobile/guard.dart';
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

  /// 저장하지 않은 변경이 있는지, 지금 작업 중인지
  bool changed = false, working = false;

  // 끌어서 옮기기: dragging 은 끄는 쪽, slot 은 지금 놓으면 들어갈 자리
  BigInt? dragging;
  int slot = 0;
  // 끌기를 시작한 손가락만 따라간다: 칸마다 누른 손가락, 손가락마다 지금 위치
  final pressed = <BigInt, int>{};
  final touches = <int, Offset>{};
  int? finger;
  Offset at = Offset.zero;
  Timer? scroller;
  final grid = GlobalKey();
  final scroll = ScrollController();
  static const pad = 12.0, gap = 8.0, ratio = .68, columns = 3;

  /// 화면에 보이는 순서. 끄는 동안에는 놓았을 때의 순서를 미리 보여 준다.
  List<PdfPageInfo> get shown {
    if (dragging == null) return pages;
    final moving = moved;
    final rest = [
      for (final p in pages)
        if (!moving.contains(p.id)) p,
    ];
    return rest..insertAll(slot.clamp(0, rest.length), pages.where((p) => moving.contains(p.id)));
  }

  /// 함께 끌려가는 쪽: 고른 쪽을 끌면 고른 것 전부, 아니면 그 쪽만
  Set<BigInt> get moved => selected.contains(dragging) ? {...selected} : {?dragging};

  void startDrag(BigInt id) {
    if (dragging != null) return;
    finger = pressed[id];
    at = touches[finger] ?? Offset.zero;
    HapticFeedback.mediumImpact();
    setState(() {
      dragging = id;
      final moving = moved;
      slot = pages.takeWhile((p) => p.id != id).where((p) => !moving.contains(p.id)).length;
    });
    // 화면 위아래 끝에 대고 있으면 따라 스크롤한다
    scroller = Timer.periodic(const Duration(milliseconds: 16), (_) {
      final box = grid.currentContext?.findRenderObject() as RenderBox?;
      if (box == null || !scroll.hasClients) return;
      final y = box.globalToLocal(at).dy;
      const edge = 70.0;
      final step = y < edge ? y - edge : (y > box.size.height - edge ? y - (box.size.height - edge) : 0.0);
      if (step == 0) return;
      final to = (scroll.offset + step.clamp(-edge, edge) / 5).clamp(0.0, scroll.position.maxScrollExtent);
      if (to == scroll.offset) return;
      scroll.jumpTo(to);
      aim();
    });
  }

  /// 손가락 아래의 칸을 계산한다. 칸 사이 틈에서도 끊기지 않는다.
  void aim() {
    final box = grid.currentContext?.findRenderObject() as RenderBox?;
    if (dragging == null || box == null) return;
    final local = box.globalToLocal(at);
    final width = (box.size.width - pad * 2 - gap * (columns - 1)) / columns;
    final column = ((local.dx - pad) / (width + gap)).floor().clamp(0, columns - 1);
    final row = ((local.dy - pad + scroll.offset) / (width / ratio + gap)).floor();
    final next = (row * columns + column).clamp(0, pages.length - moved.length);
    if (next != slot) {
      HapticFeedback.selectionClick();
      setState(() => slot = next);
    }
  }

  Future<void> endDrag({required bool drop}) async {
    scroller?.cancel();
    if (dragging == null) return;
    final moving = moved;
    final box = grid.currentContext?.findRenderObject() as RenderBox?;
    final inside = box != null && (Offset.zero & box.size).contains(box.globalToLocal(at));
    final old = pages;
    final next = shown;
    final reordered = drop && inside && Iterable.generate(old.length).any((i) => old[i].id != next[i].id);
    final end = next.lastIndexWhere((p) => moving.contains(p.id)) + 1;
    setState(() {
      dragging = null;
      if (reordered) pages = next;
    });
    if (!reordered) return;
    await change(
      () => movePages(
        doc: doc!,
        ids: Uint64List.fromList([
          for (final p in old)
            if (moving.contains(p.id)) p.id,
        ]),
        before: end < next.length ? next[end].id : null,
      ),
      failed: () => pages = old,
    );
  }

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
    scroller?.cancel();
    scroll.dispose();
    if (doc != null) closePdf(doc: doc!);
    super.dispose();
  }

  void say(String text) => ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(text)));

  /// 앞 작업이 끝나기 전에 다시 누르면 무시한다(두 번 적용 방지)
  Future<void> change(Future<List<PdfPageInfo>> Function() work, {VoidCallback? failed}) async {
    if (working) return;
    setState(() => working = true);
    try {
      final next = await work();
      if (mounted) {
        setState(() {
          pages = next;
          changed = true;
          selected.retainAll(next.map((p) => p.id));
        });
      }
    } catch (e) {
      if (mounted) {
        if (failed != null) setState(failed);
        say('$e');
      }
    }
    if (mounted) setState(() => working = false);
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
    final p = shown[i];
    final here = dragging != null && moved.contains(p.id);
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
    return Listener(
      key: ValueKey(p.id),
      onPointerDown: (e) => pressed[p.id] = e.pointer,
      child: draggable(p, i, card, c, on: on, here: here),
    );
  }

  Widget draggable(PdfPageInfo p, int i, Widget card, AppleColors c, {required bool on, required bool here}) {
    return LongPressDraggable<BigInt>(
      data: p.id,
      maxSimultaneousDrags: dragging == null && !working ? 1 : 0,
      onDragStarted: () => startDrag(p.id),
      // 카드를 손가락 위에 띄워, 놓일 파란 칸이 가려지지 않게 한다
      dragAnchorStrategy: (_, _, _) => const Offset(45, 165),
      feedback: SizedBox(
        width: 90,
        height: 130,
        child: Material(
          color: Colors.transparent,
          elevation: 12,
          borderRadius: BorderRadius.circular(14),
          child: selected.contains(p.id) && selected.length > 1
              ? Badge(label: Text('${selected.length}쪽'), child: card)
              : card,
        ),
      ),
      child: GestureDetector(
        onTap: () => setState(() => on ? selected.remove(p.id) : selected.add(p.id)),
        // 놓일 자리: 파란 빈칸과 번호
        child: here
            ? Container(
                alignment: Alignment.bottomCenter,
                padding: const EdgeInsets.only(bottom: 10),
                decoration: BoxDecoration(
                  color: c.blue.withValues(alpha: .18),
                  borderRadius: BorderRadius.circular(14),
                  border: Border.all(color: c.blue, width: 3),
                ),
                child: Text(
                  '${i + 1}번째\n여기에 놓임',
                  textAlign: TextAlign.center,
                  style: TextStyle(color: c.blue, fontSize: 14, fontWeight: FontWeight.w700),
                ),
              )
            : card,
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
    final any = selected.isNotEmpty && !working;
    return Guard(dirty: changed, child: screen(context, c, action, any));
  }

  Widget screen(
    BuildContext context,
    AppleColors c,
    Widget Function(IconData, String, VoidCallback?) action,
    bool any,
  ) {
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
            onPressed: doc == null || working ? null : () => change(() => undoChange(doc: doc!)),
          ),
          PopupMenuButton<String>(
            tooltip: '더 보기',
            enabled: doc != null && !working,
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
            onPressed: doc == null || working ? null : () => save(onlySelected: false),
          ),
        ],
      ),
      body: SafeArea(
        child: Column(
          children: [
            SizedBox(height: 4, child: working ? const LinearProgressIndicator() : null),
            Padding(
              padding: const EdgeInsets.fromLTRB(16, 8, 16, 0),
              child: Text(
                dragging == null ? '눌러서 고르고, 길게 눌러 순서를 바꿉니다.' : '파란 칸에 놓입니다. 화면 끝에 대면 더 넘어갑니다.',
                style: TextStyle(color: dragging == null ? c.sub : c.blue, fontSize: 13),
              ),
            ),
            Expanded(
              // 끌기 위치는 칸이 화면 밖으로 사라져도 받을 수 있게 목록 전체에서 듣는다
              child: Listener(
                onPointerDown: (e) => touches[e.pointer] = e.position,
                onPointerMove: (e) {
                  touches[e.pointer] = e.position;
                  if (e.pointer != finger || dragging == null) return;
                  at = e.position;
                  aim();
                },
                onPointerUp: (e) {
                  touches.remove(e.pointer);
                  if (e.pointer != finger) return;
                  at = e.position;
                  aim();
                  endDrag(drop: true);
                },
                onPointerCancel: (e) {
                  touches.remove(e.pointer);
                  if (e.pointer == finger) endDrag(drop: false);
                },
                child: GridView.builder(
                  key: grid,
                  controller: scroll,
                  padding: const EdgeInsets.all(pad),
                  gridDelegate: const SliverGridDelegateWithFixedCrossAxisCount(
                    crossAxisCount: columns,
                    childAspectRatio: ratio,
                    crossAxisSpacing: gap,
                    mainAxisSpacing: gap,
                  ),
                  itemCount: pages.length,
                  findChildIndexCallback: (key) {
                    final i = shown.indexWhere((p) => ValueKey(p.id) == key);
                    return i < 0 ? null : i;
                  },
                  itemBuilder: (_, i) => thumb(i),
                ),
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
