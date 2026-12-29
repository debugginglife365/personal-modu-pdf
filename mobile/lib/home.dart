import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:modupdf_mobile/apple_theme.dart';
import 'package:modupdf_mobile/invite.dart';
import 'package:modupdf_mobile/server.dart';
import 'package:modupdf_mobile/merge.dart';
import 'package:modupdf_mobile/src/rust/api/doc.dart';
import 'package:modupdf_mobile/store.dart';
import 'package:modupdf_mobile/tools.dart';
import 'package:modupdf_mobile/update.dart';
import 'package:modupdf_mobile/viewer.dart';

class HomeScreen extends StatefulWidget {
  const HomeScreen(this.store, {super.key});
  final Store store;

  @override
  State<HomeScreen> createState() => _HomeScreenState();
}

class _HomeScreenState extends State<HomeScreen> {
  Store get store => widget.store;
  bool busy = false;

  @override
  void initState() {
    super.initState();
    native.setMethodCallHandler((call) async {
      if (call.method == 'opened') await open(call.arguments as String);
      if (call.method == 'openFailed') say(call.arguments as String);
    });
    WidgetsBinding.instance.addPostFrameCallback((_) async {
      await take('initial');
      if (mounted) await checkUpdate(context, quiet: true);
    });
  }

  void say(String text) {
    if (mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(text)));
  }

  Future<void> take(String method) async {
    try {
      final path = await native.invokeMethod<String>(method);
      if (path != null) await open(path);
    } on PlatformException catch (e) {
      say(e.message ?? '파일을 읽지 못했습니다');
    }
  }

  Future<void> openSaved(String? path) async {
    if (path != null) await open(path);
  }

  Future<void> open(String path) async {
    if (busy || !mounted) return;
    setState(() => busy = true);
    final OpenReply reply;
    String? password;
    try {
      var r = await openPdf(path: path);
      while (r.locked && mounted) {
        password = await askPassword(r.error ?? '암호가 필요합니다');
        if (password == null) break;
        r = await openPdf(path: path, password: password);
      }
      reply = r;
    } catch (e) {
      say('열지 못했습니다. $e');
      return;
    } finally {
      // 여는 데 실패해도 버튼이 잠긴 채 남지 않게
      if (mounted) setState(() => busy = false);
    }
    if (!mounted) return;
    final doc = reply.doc;
    if (doc == null) {
      if (!reply.locked) say(reply.error ?? '열지 못했습니다');
      return;
    }
    store.opened(path, doc.pages.length);
    final navigator = Navigator.of(context)..popUntil((r) => r.isFirst);
    final saved = await navigator.push(
      MaterialPageRoute<String>(
        builder: (_) => ViewerScreen(doc, path, password: password, store: store),
      ),
    );
    await closePdf(doc: doc.id);
    // 편집해서 새로 저장했으면 그 파일을 이어서 연다
    if (saved != null) await open(saved);
  }

  Future<String?> askPassword(String message) {
    var value = '';
    return showDialog<String>(
      context: context,
      builder: (context) => AlertDialog(
        title: const Text('암호'),
        content: TextField(
          autofocus: true,
          obscureText: true,
          decoration: InputDecoration(helperText: message),
          onChanged: (v) => value = v,
          onSubmitted: (v) => Navigator.pop(context, v),
        ),
        actions: [
          TextButton(onPressed: () => Navigator.pop(context), child: const Text('취소')),
          FilledButton(onPressed: () => Navigator.pop(context, value), child: const Text('열기')),
        ],
      ),
    );
  }

  Future<void> confirmRemove(Recent r) async {
    final yes = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: const Text('목록에서 지우기'),
        content: Text('${r.name}\n\n앱에 복사해 둔 파일도 지웁니다. 받은 곳의 원본은 그대로입니다.'),
        actions: [
          TextButton(onPressed: () => Navigator.pop(context, false), child: const Text('취소')),
          FilledButton(onPressed: () => Navigator.pop(context, true), child: const Text('지우기')),
        ],
      ),
    );
    if (yes == true) store.remove(r);
  }

  @override
  Widget build(BuildContext context) {
    final c = AppleColors.of(context);
    return Scaffold(
      appBar: AppBar(
        title: Text('모두의 PDF', style: appleLargeTitle.copyWith(color: c.text)),
        actions: [
          PopupMenuButton<Object>(
            tooltip: '메뉴',
            icon: const Icon(Icons.more_horiz),
            onSelected: (v) {
              if (v is ThemeMode) store.setTheme(v);
              if (v == 'server') {
                Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => InviteScreen(store)));
              }
              if (v == 'update') checkUpdate(context);
            },
            itemBuilder: (_) => [
              for (final (mode, label) in const [
                (ThemeMode.system, '휴대폰 설정 따름'),
                (ThemeMode.light, '밝게'),
                (ThemeMode.dark, '어둡게'),
              ])
                CheckedPopupMenuItem(value: mode, checked: store.theme == mode, child: Text(label)),
              const PopupMenuDivider(),
              if (serverEnabled) const PopupMenuItem(value: 'server', child: Text('서버 정밀 OCR')),
              const PopupMenuItem(value: 'update', child: Text('새 버전 확인')),
            ],
          ),
        ],
      ),
      body: ListView(
        padding: EdgeInsets.fromLTRB(16, 8, 16, 24 + MediaQuery.paddingOf(context).bottom),
        children: [
          FilledButton(
            onPressed: busy ? null : () => take('pick'),
            style: FilledButton.styleFrom(minimumSize: const Size.fromHeight(52)),
            child: Text(busy ? '여는 중' : 'PDF 열기'),
          ),
          const SizedBox(height: 8),
          Row(
            children: [
              Expanded(
                child: OutlinedButton.icon(
                  onPressed: busy ? null : () async => openSaved(await scanDocument(context)),
                  icon: const Icon(Icons.document_scanner_outlined),
                  label: const Text('스캔'),
                ),
              ),
              const SizedBox(width: 8),
              Expanded(
                child: OutlinedButton.icon(
                  onPressed: busy ? null : () async => openSaved(await mergeScreen(context, store)),
                  icon: const Icon(Icons.merge),
                  label: const Text('합치기'),
                ),
              ),
            ],
          ),
          const SizedBox(height: 24),
          if (store.recent.isNotEmpty)
            Padding(
              padding: const EdgeInsets.only(left: 4, bottom: 8),
              child: Text(
                '최근 문서',
                style: TextStyle(color: c.sub, fontWeight: FontWeight.w700),
              ),
            ),
          for (final r in store.recent)
            Card(
              child: ListTile(
                leading: const Icon(Icons.description_outlined),
                title: Text(r.name, maxLines: 2, overflow: TextOverflow.ellipsis),
                subtitle: Text('${when(r.opened)}, ${r.pages}쪽, ${size(r.size)}'),
                onTap: () => open(r.path),
                onLongPress: () => confirmRemove(r),
              ),
            ),
          Padding(
            padding: const EdgeInsets.fromLTRB(4, 12, 4, 0),
            child: Text('문서는 이 휴대폰 안에서만 처리합니다.', style: TextStyle(color: c.sub, fontSize: 13)),
          ),
        ],
      ),
    );
  }
}

String when(DateTime t) {
  final now = DateTime.now();
  final days = DateTime(now.year, now.month, now.day).difference(DateTime(t.year, t.month, t.day)).inDays;
  if (days == 0) return '오늘';
  if (days == 1) return '어제';
  return t.year == now.year ? '${t.month}월 ${t.day}일' : '${t.year}년 ${t.month}월 ${t.day}일';
}

String size(int bytes) =>
    bytes < 1024 * 1024 ? '${(bytes / 1024).ceil()}KB' : '${(bytes / 1024 / 1024).toStringAsFixed(1)}MB';
