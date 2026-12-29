import 'dart:io';

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:modupdf_mobile/store.dart';

/// 파일이 여러 개 나오는 작업의 결과. PDF 를 누르면 그 파일을 연다.
Future<String?> showResults(BuildContext context, List<String> paths, String docsDir) =>
    Navigator.of(context).push<String>(MaterialPageRoute(builder: (_) => _Results(paths, docsDir)));

class _Results extends StatelessWidget {
  const _Results(this.paths, this.docsDir);
  final List<String> paths;
  final String docsDir;

  @override
  Widget build(BuildContext context) {
    final messenger = ScaffoldMessenger.of(context);
    return Scaffold(
      appBar: AppBar(title: Text('파일 ${paths.length}개')),
      body: SafeArea(
        child: Column(
          children: [
            Expanded(
              child: ListView(
                padding: const EdgeInsets.all(16),
                children: [
                  for (final p in paths)
                    Card(
                      child: ListTile(
                        leading: const Icon(Icons.insert_drive_file_outlined),
                        title: Text(p.split('/').last, maxLines: 2, overflow: TextOverflow.ellipsis),
                        onTap: p.toLowerCase().endsWith('.pdf')
                            ? () => Navigator.pop(context, File(p).copySync('$docsDir/${p.split('/').last}').path)
                            : null,
                      ),
                    ),
                ],
              ),
            ),
            Padding(
              padding: const EdgeInsets.all(16),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  FilledButton(onPressed: () => native.invokeMethod('shareMany', paths), child: const Text('모두 공유')),
                  const SizedBox(height: 8),
                  OutlinedButton(
                    onPressed: () async {
                      try {
                        await native.invokeMethod('saveDownloads', paths);
                        messenger.showSnackBar(const SnackBar(content: Text('다운로드 폴더의 ModuPDF 에 저장했습니다')));
                      } on PlatformException catch (e) {
                        messenger.showSnackBar(SnackBar(content: Text(e.message ?? '저장하지 못했습니다')));
                      }
                    },
                    child: const Text('다운로드 폴더에 저장'),
                  ),
                ],
              ),
            ),
          ],
        ),
      ),
    );
  }
}
