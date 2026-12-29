import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:modupdf_mobile/apple_theme.dart';
import 'package:modupdf_mobile/save_screen.dart';
import 'package:modupdf_mobile/src/rust/api/tools.dart';
import 'package:modupdf_mobile/store.dart';

/// PDF 와 사진을 골라 순서를 정해 하나로 합친다. 저장한 경로를 돌려준다.
Future<String?> mergeScreen(BuildContext context, Store store, {String? first}) =>
    Navigator.of(context).push<String>(MaterialPageRoute(builder: (_) => _MergeScreen(store, first)));

class _MergeScreen extends StatefulWidget {
  const _MergeScreen(this.store, this.first);
  final Store store;
  final String? first;

  @override
  State<_MergeScreen> createState() => _MergeScreenState();
}

class _MergeScreenState extends State<_MergeScreen> {
  late final files = <String>[?widget.first];

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addPostFrameCallback((_) => add());
  }

  Future<void> add() async {
    final messenger = ScaffoldMessenger.of(context);
    try {
      final picked = await native.invokeMethod<List<Object?>>('pickMany');
      if (mounted && picked != null) setState(() => files.addAll(picked.cast<String>()));
    } on PlatformException catch (e) {
      messenger.showSnackBar(SnackBar(content: Text(e.message ?? '파일을 읽지 못했습니다')));
    }
  }

  Future<void> merge() async {
    final path = await saveScreen(
      context,
      store: widget.store,
      suggestedName: '합친 문서',
      write: (path) => mergeFiles(paths: files, path: path),
    );
    if (path != null && mounted) Navigator.pop(context, path);
  }

  @override
  Widget build(BuildContext context) {
    final c = AppleColors.of(context);
    return Scaffold(
      appBar: AppBar(
        title: const Text('합치기'),
        actions: [IconButton(tooltip: '파일 더하기', icon: const Icon(Icons.add), onPressed: add)],
      ),
      body: SafeArea(
        child: Column(
          children: [
            Expanded(
              child: files.isEmpty
                  ? Center(
                      child: Text('오른쪽 위 +로 PDF나 사진을 고르세요', style: TextStyle(color: c.sub)),
                    )
                  : ReorderableListView.builder(
                      padding: const EdgeInsets.all(16),
                      itemCount: files.length,
                      onReorderItem: (from, to) => setState(() => files.insert(to, files.removeAt(from))),
                      itemBuilder: (_, i) => Card(
                        key: ValueKey('$i ${files[i]}'),
                        child: ListTile(
                          leading: Text('${i + 1}'),
                          title: Text(files[i].split('/').last, maxLines: 2, overflow: TextOverflow.ellipsis),
                          trailing: IconButton(
                            tooltip: '빼기',
                            icon: const Icon(Icons.close),
                            onPressed: () => setState(() => files.removeAt(i)),
                          ),
                        ),
                      ),
                    ),
            ),
            Padding(
              padding: const EdgeInsets.all(16),
              child: FilledButton(
                onPressed: files.length < 2 && !files.any((f) => f.endsWith('.jpg')) ? null : merge,
                style: FilledButton.styleFrom(minimumSize: const Size.fromHeight(52)),
                child: const Text('합치기'),
              ),
            ),
          ],
        ),
      ),
    );
  }
}
