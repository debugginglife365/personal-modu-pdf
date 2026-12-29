import 'dart:math';

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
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

  /// 글자 고르기: 쪽, 낱말, 고른 범위
  int? pickPage;
  List<PageWord> words = [];
  int from = 0, to = 0;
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

  /// [at] 은 쪽 안의 0~1 좌표. 가장 가까운 낱말
  int nearest(List<PageWord> list, Offset at) {
    var best = 0;
    var dist = double.infinity;
    for (var i = 0; i < list.length; i++) {
      final w = list[i];
      final dx = max(0.0, max(w.x - at.dx, at.dx - w.x - w.w)), dy = max(0.0, max(w.y - at.dy, at.dy - w.y - w.h));
      final d = dx * dx + dy * dy * 4;
      if (d < dist) {
        best = i;
        dist = d;
      }
    }
    return best;
  }

  Future<void> pickStart(int i, Offset at) async {
    final list = await pageWords(doc: widget.doc.id, pageId: pages[i].id);
    if (!mounted) return;
    if (list.isEmpty) {
      ScaffoldMessenger.of(context).showSnackBar(const SnackBar(content: Text('이 쪽에는 고를 글자가 없습니다')));
      return;
    }
    final hit = nearest(list, at);
    setState(() {
      pickPage = i;
      words = list;
      from = to = hit;
    });
  }

  /// 고르는 중에 누르면 그 낱말까지 넓힌다
  void pickTo(int i, Offset at) {
    if (pickPage != i) return setState(() => pickPage = null);
    final hit = nearest(words, at);
    setState(() {
      if (hit < from) {
        from = hit;
      } else {
        to = hit;
      }
    });
  }

  String get picked => words.sublist(from, to + 1).map((w) => w.text).join(' ');

  Widget pickBar() => Material(
    color: AppleColors.of(context).card,
    child: ListTile(
      title: Text(picked, maxLines: 2, overflow: TextOverflow.ellipsis),
      subtitle: const Text('다른 낱말을 누르면 거기까지 고릅니다.'),
      trailing: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          IconButton(
            tooltip: '쪽 전체',
            icon: const Icon(Icons.select_all),
            onPressed: () => setState(() {
              from = 0;
              to = words.length - 1;
            }),
          ),
          IconButton(
            tooltip: '복사',
            icon: const Icon(Icons.copy),
            onPressed: () {
              Clipboard.setData(ClipboardData(text: picked));
              setState(() => pickPage = null);
              ScaffoldMessenger.of(context).showSnackBar(const SnackBar(content: Text('복사했습니다')));
            },
          ),
          IconButton(tooltip: '닫기', icon: const Icon(Icons.close), onPressed: () => setState(() => pickPage = null)),
        ],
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
      bottomNavigationBar: AppleTabBar(
        child: NavigationBar(
          selectedIndex: 0,
          indicatorColor: Colors.transparent,
          labelTextStyle: WidgetStatePropertyAll(TextStyle(fontSize: 12, color: c.text)),
          onDestinationSelected: (i) => edit([openSign, openMask, openPages, openTools][i]),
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
            if (pickPage != null) pickBar(),
            if (blank > 0)
              Material(
                color: c.card,
                child: ListTile(
                  leading: const Icon(Icons.text_fields),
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
                          panEnabled: zoomed,
                          onInteractionEnd: (_) => setState(() => zoomed = zoom.value.getMaxScaleOnAxis() > 1.01),
                          child: ListView.builder(
                            controller: scroll,
                            physics: zoomed || fingers > 1 ? const NeverScrollableScrollPhysics() : null,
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
    return GestureDetector(
      onLongPressStart: (d) => pickStart(i, unit(d.localPosition)),
      onTapUp: pickPage == null ? null : (d) => pickTo(i, unit(d.localPosition)),
      child: paper(i, width, height, pixels),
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
            children: [
              Image.memory(shot.data!, fit: BoxFit.fill, gaplessPlayback: true),
              if (pickPage == i)
                for (final w in words.sublist(from, to + 1))
                  Positioned(
                    left: w.x * width,
                    top: w.y * height,
                    width: w.w * width,
                    height: w.h * height,
                    child: const ColoredBox(color: Color(0x553B82F6)),
                  ),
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
