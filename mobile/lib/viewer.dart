import 'dart:math';

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:modupdf_mobile/ocr_icon.dart';
import 'package:modupdf_mobile/apple_theme.dart';
import 'package:modupdf_mobile/edit/mask.dart';
import 'package:modupdf_mobile/edit/sign.dart';
import 'package:modupdf_mobile/pages.dart';
import 'package:modupdf_mobile/target.dart';
import 'package:modupdf_mobile/tools.dart';
import 'package:modupdf_mobile/search.dart';
import 'package:modupdf_mobile/src/rust/api/doc.dart';
import 'package:modupdf_mobile/src/rust/api/ocr.dart';
import 'package:modupdf_mobile/store.dart';

const _gap = 12.0;

class ViewerScreen extends StatefulWidget {
  const ViewerScreen(this.doc, this.path, {super.key, this.password, required this.store});
  final PdfInfo doc;
  final String path;
  final String? password;
  final Store store;

  @override
  State<ViewerScreen> createState() => _ViewerScreenState();
}

class _ViewerScreenState extends State<ViewerScreen> {
  final scroll = ScrollController();
  final zoom = TransformationController();
  final images = <int, Future<Uint8List>>{};
  List<double> tops = [];
  int page = 0, fingers = 0;
  bool zoomed = false;

  /// 글자가 없어 검색되지 않는 쪽 수
  int blank = 0;
  Hit? marked;

  /// 글자 고르기: 쪽, 글자들, 고른 범위(양 끝 포함)
  int? pickPage;
  List<PageWord> words = [];
  int from = 0, to = 0, anchor = 0, anchorEnd = 0;
  bool handling = false;
  final pickedSheet = GlobalKey();
  String query = '';

  List<PdfPageInfo> get pages => widget.doc.pages;

  @override
  void initState() {
    super.initState();
    pagesWithoutText(doc: widget.doc.id).then((ids) {
      if (mounted) setState(() => blank = ids.length);
    }, onError: (Object _) {});
    scroll.addListener(() {
      final middle = scroll.offset + scroll.position.viewportDimension / 2;
      final now = max(0, tops.lastIndexWhere((t) => t <= middle));
      if (now != page) setState(() => page = now);
    });
  }

  @override
  void dispose() {
    scroll.dispose();
    zoom.dispose();
    super.dispose();
  }

  /// 최근에 본 쪽 그림 12장까지 들고 있는다
  Future<Uint8List> image(int i, int width) {
    final found = images.remove(i);
    final future = found ?? renderPage(doc: widget.doc.id, pageId: pages[i].id, width: width);
    images[i] = future;
    if (images.length > 12) images.remove(images.keys.first);
    return future;
  }

  /// [down] 은 그 쪽 안에서의 높이(0~1). 찾은 줄이 화면 위쪽 1/4에 오게 한다.
  void jump(int i, [double? down]) {
    zoom.value = Matrix4.identity();
    setState(() => zoomed = false);
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!scroll.hasClients) return;
      final end = i + 1 < tops.length ? tops[i + 1] : scroll.position.maxScrollExtent;
      final line = down == null ? 0.0 : (end - tops[i]) * down - scroll.position.viewportDimension / 4;
      scroll.jumpTo((tops[i] + max(0.0, line)).clamp(0.0, scroll.position.maxScrollExtent));
    });
  }

  /// [at] 은 쪽 안의 0~1 좌표. 가장 가까운 글자(빈칸 제외)
  int nearest(List<PageWord> list, Offset at) {
    var best = 0;
    var dist = double.infinity;
    for (var i = 0; i < list.length; i++) {
      final w = list[i];
      if (w.w == 0) continue;
      final dx = max(0.0, max(w.x - at.dx, at.dx - w.x - w.w)), dy = max(0.0, max(w.y - at.dy, at.dy - w.y - w.h));
      final d = dx * dx + dy * dy * 9;
      if (d < dist) {
        best = i;
        dist = d;
      }
    }
    return best;
  }

  bool blankAt(List<PageWord> list, int i) => list[i].text.trim().isEmpty;

  int picking = 0;

  /// 길게 누르면 그 낱말부터 고른다
  Future<void> pickStart(int i, Offset at) async {
    final mine = ++picking;
    final list = await pageWords(doc: widget.doc.id, pageId: pages[i].id);
    // 그 사이 다른 곳을 눌렀으면 늦게 온 결과는 버린다
    if (!mounted || mine != picking) return;
    if (list.every((w) => w.w == 0)) {
      ScaffoldMessenger.of(context).showSnackBar(const SnackBar(content: Text('이 쪽에는 고를 글자가 없습니다')));
      return;
    }
    var a = nearest(list, at), b = a;
    while (a > 0 && !blankAt(list, a - 1)) {
      a--;
    }
    while (b < list.length - 1 && !blankAt(list, b + 1)) {
      b++;
    }
    HapticFeedback.selectionClick();
    setState(() {
      pickPage = i;
      words = list;
      from = anchor = a;
      to = anchorEnd = b;
    });
  }

  /// 누른 채 끌면 처음 낱말에서 손가락까지
  void pickDrag(Offset at) {
    if (pickPage == null) return;
    final hit = nearest(words, at);
    setState(() {
      from = min(anchor, hit);
      to = max(anchorEnd, hit);
    });
  }

  /// 손잡이를 끄는 동안. 손가락에 가려지지 않게 조금 위의 글자를 잡는다
  void handleMove(Offset global, bool start) {
    final box = pickedSheet.currentContext?.findRenderObject() as RenderBox?;
    if (box == null) return;
    final local = box.globalToLocal(global - const Offset(0, 28));
    final hit = nearest(words, Offset(local.dx / box.size.width, local.dy / box.size.height));
    setState(() {
      if (start) {
        from = min(hit, to);
      } else {
        to = max(hit, from);
      }
    });
  }

  String get picked => words.sublist(from, to + 1).map((w) => w.text).join().trim();

  /// 고른 글자의 상자를 줄 단위로 합친다
  List<Rect> pickedLines() {
    final lines = <Rect>[];
    for (final w in words.sublist(from, to + 1)) {
      if (w.w == 0) continue;
      final r = Rect.fromLTWH(w.x, w.y, w.w, w.h);
      if (lines.isNotEmpty && (lines.last.center.dy - r.center.dy).abs() < r.height * .6 && r.left >= lines.last.left) {
        lines.last = lines.last.expandToInclude(r);
      } else {
        lines.add(r);
      }
    }
    return lines;
  }

  /// 고른 범위의 처음과 끝에 붙는 손잡이. 끄는 동안에는 화면이 밀리지 않는다
  Widget handle(Offset at, bool start) => Positioned(
    // 줄이 늘어나 형광 상자 수가 바뀌어도 끌던 손잡이가 다른 것으로 바뀌지 않게
    key: ValueKey(start),
    // 양 끝에서 바깥으로 비켜 두어 고른 글자를 덜 가린다
    left: at.dx - 22 + (start ? -6 : 6),
    top: at.dy - 4,
    width: 44,
    height: 44,
    child: Listener(
      behavior: HitTestBehavior.opaque,
      onPointerDown: (_) => setState(() => handling = true),
      onPointerMove: (e) => handleMove(e.position, start),
      onPointerUp: (_) => setState(() => handling = false),
      onPointerCancel: (_) => setState(() => handling = false),
      child: Align(
        alignment: Alignment.topCenter,
        child: Container(
          width: 14,
          height: 14,
          decoration: const BoxDecoration(color: Color(0xFF007AFF), shape: BoxShape.circle),
        ),
      ),
    ),
  );

  Widget pickBar() => Material(
    color: AppleColors.of(context).card,
    child: SafeArea(
      top: false,
      child: Padding(
        padding: const EdgeInsets.fromLTRB(16, 8, 8, 8),
        child: Row(
          children: [
            Expanded(child: Text(picked.replaceAll('\n', ' '), maxLines: 2, overflow: TextOverflow.ellipsis)),
            TextButton(
              onPressed: () => setState(() {
                from = 0;
                to = words.length - 1;
              }),
              child: const Text('전체'),
            ),
            FilledButton(
              onPressed: () {
                Clipboard.setData(ClipboardData(text: picked));
                setState(() => pickPage = null);
                ScaffoldMessenger.of(context).showSnackBar(const SnackBar(content: Text('복사했습니다')));
              },
              child: const Text('복사'),
            ),
            IconButton(tooltip: '닫기', icon: const Icon(Icons.close), onPressed: () => setState(() => pickPage = null)),
          ],
        ),
      ),
    ),
  );

  Future<void> find() async {
    final result = await Navigator.of(context)
        .push<SearchPick>(MaterialPageRoute(builder: (_) => SearchScreen(widget.doc.id, query)));
    if (result == null || !mounted) return;
    setState(() {
      query = result.query;
      marked = result.hit;
    });
    jump(result.page, result.hit?.boxes.firstOrNull?.y);
  }

  Future<void> edit(Future<String?> Function(BuildContext, Target) screen) async {
    final saved = await screen(context, Target(widget.path, widget.password, page, widget.store));
    if (saved != null && mounted) Navigator.pop(context, saved);
  }

  @override
  Widget build(BuildContext context) {
    final c = AppleColors.of(context);
    final ratio = MediaQuery.devicePixelRatioOf(context);
    return Scaffold(
      backgroundColor: c.fill,
      // 글자를 고르는 동안에는 아래 막대가 복사 막대로 바뀐다(문서가 밀리지 않는다)
      bottomNavigationBar: pickPage != null
          ? pickBar()
          : AppleTabBar(
              child: NavigationBar(
                selectedIndex: 0,
                indicatorColor: Colors.transparent,
                labelTextStyle: WidgetStatePropertyAll(TextStyle(fontSize: 12, color: c.text)),
                onDestinationSelected: (i) => edit([openSign, openMask, openOcr, openPages, openTools][i]),
                destinations: [
                  NavigationDestination(
                    icon: Icon(Icons.draw_outlined, color: c.text),
                    selectedIcon: Icon(Icons.draw_outlined, color: c.text),
                    label: '서명·글자',
                  ),
                  NavigationDestination(
                    icon: Icon(Icons.visibility_off_outlined, color: c.text),
                    selectedIcon: Icon(Icons.visibility_off_outlined, color: c.text),
                    label: '마스킹',
                  ),
                  NavigationDestination(
                    icon: OcrIcon(color: c.text),
                    selectedIcon: OcrIcon(color: c.text),
                    label: 'OCR',
                  ),
                  NavigationDestination(
                    icon: Icon(Icons.grid_view_outlined, color: c.text),
                    selectedIcon: Icon(Icons.grid_view_outlined, color: c.text),
                    label: '쪽 정리',
                  ),
                  NavigationDestination(
                    icon: Icon(Icons.menu, color: c.text),
                    selectedIcon: Icon(Icons.menu, color: c.text),
                    label: '도구',
                  ),
                ],
              ),
            ),
      appBar: AppBar(
        title: Text(
          widget.path.split('/').last.replaceFirst(RegExp(r'\.pdf$', caseSensitive: false), ''),
          maxLines: 1,
          overflow: TextOverflow.ellipsis,
          style: TextStyle(fontFamily: appleFont, fontSize: 18, fontWeight: FontWeight.w700, color: c.text),
        ),
        actions: [
          IconButton(tooltip: '검색·목차', icon: const Icon(Icons.search), onPressed: find),
          IconButton(
            tooltip: '공유',
            icon: const Icon(Icons.ios_share),
            onPressed: () => native.invokeMethod('share', widget.path),
          ),
        ],
      ),
      body: SafeArea(
        top: false,
        child: Column(
          children: [
            if (blank > 0)
              Material(
                color: c.card,
                child: ListTile(
                  leading: const OcrIcon(),
                  title: Text('글자가 없는 쪽이 $blank쪽 있습니다'),
                  subtitle: const Text('누르면 글자를 읽어 검색되게 합니다.'),
                  onTap: () => edit(openOcr),
                ),
              ),
            Expanded(
              child: LayoutBuilder(
                builder: (context, box) {
                  final width = box.maxWidth - _gap * 2;
                  var y = 0.0;
                  tops = [
                    for (final p in pages)
                      () {
                        final top = y;
                        y += width * p.height / p.width + _gap;
                        return top;
                      }(),
                  ];
                  // 확대해서 볼 수 있게 화면 폭보다 크게 그린다
                  final pixels = min(2400, (width * ratio * 1.6).round());
                  return Stack(
                    children: [
                      // 손가락 두 개가 닿으면 목록 스크롤을 멈춰 확대가 되게 한다
                      Listener(
                        onPointerDown: (_) => setState(() => fingers++),
                        onPointerUp: (_) => setState(() => fingers = max(0, fingers - 1)),
                        onPointerCancel: (_) => setState(() => fingers = max(0, fingers - 1)),
                        child: InteractiveViewer(
                          transformationController: zoom,
                          maxScale: 5,
                          panEnabled: zoomed && !handling,
                          onInteractionEnd: (_) => setState(() => zoomed = zoom.value.getMaxScaleOnAxis() > 1.01),
                          child: ListView.builder(
                            controller: scroll,
                            physics: zoomed || fingers > 1 || handling ? const NeverScrollableScrollPhysics() : null,
                            padding: const EdgeInsets.fromLTRB(_gap, _gap, _gap, 64),
                            itemCount: pages.length,
                            itemBuilder: (_, i) => sheet(i, width, pixels),
                          ),
                        ),
                      ),
                      Positioned(
                        bottom: 16,
                        left: 0,
                        right: 0,
                        child: IgnorePointer(
                          child: Center(
                            child: Container(
                              padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 5),
                              decoration: ShapeDecoration(color: c.card, shape: const StadiumBorder()),
                              child: Text(
                                '${page + 1} / ${pages.length}',
                                style: TextStyle(color: c.text, fontSize: 13),
                              ),
                            ),
                          ),
                        ),
                      ),
                    ],
                  );
                },
              ),
            ),
          ],
        ),
      ),
    );
  }

  Widget sheet(int i, double width, int pixels) {
    final height = width * pages[i].height / pages[i].width;
    Offset unit(Offset p) => Offset(p.dx / width, p.dy / height);
    final chosen = pickPage == i;
    return GestureDetector(
      onLongPressStart: (d) => pickStart(i, unit(d.localPosition)),
      onLongPressMoveUpdate: (d) => pickDrag(unit(d.localPosition)),
      onTap: pickPage == null ? null : () => setState(() => pickPage = null),
      child: KeyedSubtree(key: chosen ? pickedSheet : null, child: paper(i, width, height, pixels)),
    );
  }

  Widget paper(int i, double width, double height, int pixels) {
    return Container(
      width: width,
      height: height,
      margin: const EdgeInsets.only(bottom: _gap),
      color: Colors.white, // 종이는 테마와 관계없이 희다
      child: FutureBuilder<Uint8List>(
        future: image(i, pixels),
        builder: (context, shot) {
          if (shot.hasError) {
            return Center(
              child: Text('${i + 1}쪽을 그리지 못했습니다', style: const TextStyle(color: Colors.black)),
            );
          }
          if (!shot.hasData) return const Center(child: CircularProgressIndicator());
          return Stack(
            fit: StackFit.expand,
            clipBehavior: Clip.none,
            children: [
              Image.memory(shot.data!, fit: BoxFit.fill, gaplessPlayback: true),
              if (pickPage == i)
                for (final r in pickedLines())
                  Positioned(
                    left: r.left * width,
                    top: r.top * height,
                    width: r.width * width,
                    height: r.height * height,
                    child: const ColoredBox(color: Color(0x553B82F6)),
                  ),
              if (pickPage == i && pickedLines().isNotEmpty) ...[
                handle(Offset(pickedLines().first.left * width, pickedLines().first.bottom * height), true),
                handle(Offset(pickedLines().last.right * width, pickedLines().last.bottom * height), false),
              ],
              if (marked?.page == i)
                for (final b in marked!.boxes)
                  Positioned(
                    left: b.x * width,
                    top: b.y * height,
                    width: b.w * width,
                    height: b.h * height,
                    child: const ColoredBox(color: Color(0x66FFCC00)),
                  ),
            ],
          );
        },
      ),
    );
  }
}
