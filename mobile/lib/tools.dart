import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:modupdf_mobile/ocr_icon.dart';
import 'package:modupdf_mobile/edit/mask.dart';
import 'package:modupdf_mobile/merge.dart';
import 'package:modupdf_mobile/more.dart';
import 'package:modupdf_mobile/ocr.dart';
import 'package:modupdf_mobile/save_screen.dart';
import 'package:modupdf_mobile/src/rust/api/doc.dart';
import 'package:modupdf_mobile/src/rust/api/tools.dart';
import 'package:modupdf_mobile/store.dart';
import 'package:modupdf_mobile/target.dart';

/// 글자 인식. 적용했거나 새로 저장한 파일 경로.
Future<String?> openOcr(BuildContext context, Target target) =>
    Navigator.of(context).push<String>(MaterialPageRoute(builder: (_) => OcrScreen(target)));

/// 도구(시안 7). 새로 저장한 파일 경로를 돌려준다.
Future<String?> openTools(BuildContext context, Target target) =>
    Navigator.of(context).push<String>(MaterialPageRoute(builder: (_) => _ToolsScreen(target)));

/// 카메라 문서 스캔. 결과 PDF 경로.
Future<String?> scanDocument(BuildContext context) async {
  final messenger = ScaffoldMessenger.of(context);
  try {
    return await native.invokeMethod<String>('scan');
  } on PlatformException catch (e) {
    messenger.showSnackBar(SnackBar(content: Text(e.message ?? '스캔하지 못했습니다')));
    return null;
  }
}

class _ToolsScreen extends StatelessWidget {
  const _ToolsScreen(this.target);
  final Target target;

  Future<void> compress(BuildContext context) async {
    final level = await showDialog<(int, int)>(
      context: context,
      builder: (context) => SimpleDialog(
        title: const Text('압축 정도'),
        children: [
          for (final (label, value) in const [('선명하게', (200, 85)), ('보통', (150, 70)), ('가장 작게', (100, 55))])
            SimpleDialogOption(onPressed: () => Navigator.pop(context, value), child: Text(label)),
        ],
      ),
    );
    if (level == null || !context.mounted) return;
    final PdfInfo doc;
    try {
      doc = await target.open();
    } catch (e) {
      if (context.mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text('$e')));
      return;
    }
    if (!context.mounted) return closePdf(doc: doc.id);
    final saved = await saveScreen(
      context,
      store: target.store,
      suggestedName: '${target.stem}_압축',
      write: (path) => compressPdf(doc: doc.id, path: path, dpi: level.$1, quality: level.$2),
    );
    await closePdf(doc: doc.id);
    if (saved != null && context.mounted) Navigator.pop(context, saved);
  }

  @override
  Widget build(BuildContext context) {
    void done(String? path) {
      if (path != null && context.mounted) Navigator.pop(context, path);
    }

    Widget tool(Widget icon, String title, String about, Future<void> Function() run) => Card(
      child: ListTile(leading: icon, title: Text(title), subtitle: Text(about), onTap: run),
    );

    return Scaffold(
      appBar: AppBar(title: const Text('도구')),
      body: SafeArea(
        child: ListView(
          padding: const EdgeInsets.all(16),
          children: [
            tool(const Icon(Icons.merge), '합치기', '다른 PDF나 사진을 뒤에 붙입니다.', () async {
              done(await mergeScreen(context, target.store, first: target.path));
            }),
            tool(const Icon(Icons.document_scanner_outlined), '카메라 스캔', '테두리를 잡아 PDF로 만듭니다.', () async {
              done(await scanDocument(context));
            }),
            tool(const Icon(Icons.compress), '압축', '용량을 줄여 새 파일로 저장합니다.', () => compress(context)),
            tool(const Icon(Icons.lock_outline), '암호·숨은 정보', '암호를 걸거나 풀고, 작성자와 메모를 지웁니다.', () async {
              done(await openMask(context, target));
            }),
            tool(const OcrIcon(), '글자 인식(OCR)', '스캔 문서를 검색할 수 있게 만듭니다.', () async {
              done(await openOcr(context, target));
            }),
            MoreTools(target),
          ],
        ),
      ),
    );
  }
}
