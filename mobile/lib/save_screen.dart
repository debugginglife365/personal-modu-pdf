import 'dart:io';

import 'package:material_ui/material_ui.dart';
import 'package:modupdf_mobile/apple_theme.dart';
import 'package:modupdf_mobile/store.dart';

/// 저장 화면(시안 8). [write] 가 받은 경로에 PDF를 만든다. 결과로 저장한 경로를 돌려준다.
Future<String?> saveScreen(
  BuildContext context, {
  required Store store,
  required String suggestedName,
  required Future<void> Function(String path) write,
}) => Navigator.of(context).push<String>(MaterialPageRoute(builder: (_) => _SaveScreen(store, suggestedName, write)));

class _SaveScreen extends StatefulWidget {
  const _SaveScreen(this.store, this.name, this.write);
  final Store store;
  final String name;
  final Future<void> Function(String path) write;

  @override
  State<_SaveScreen> createState() => _SaveScreenState();
}

class _SaveScreenState extends State<_SaveScreen> {
  late final input = TextEditingController(text: widget.name);
  bool busy = false;

  @override
  void dispose() {
    input.dispose();
    super.dispose();
  }

  Future<void> save({required bool share}) async {
    final messenger = ScaffoldMessenger.of(context);
    var name = input.text.trim().replaceAll(RegExp(r'[\\/:*?"<>|]'), '_');
    if (name.isEmpty) return;
    if (!name.toLowerCase().endsWith('.pdf')) name = '$name.pdf';
    setState(() => busy = true);
    String? made;
    try {
      final stem = name.substring(0, name.length - 4);
      var path = '${widget.store.docsDir}/$name';
      for (var n = 2; File(path).existsSync(); n++) {
        path = '${widget.store.docsDir}/$stem ($n).pdf';
      }
      made = path;
      await widget.write(path);
      made = null;
      if (share) {
        await native.invokeMethod('share', path);
      } else {
        final done = await native.invokeMethod<bool>('saveTo', path);
        if (done != true) {
          File(path).deleteSync();
          if (mounted) setState(() => busy = false);
          return;
        }
        messenger.showSnackBar(const SnackBar(content: Text('휴대폰에 저장했습니다')));
      }
      if (mounted) Navigator.pop(context, path);
    } catch (e) {
      if (made != null && File(made).existsSync()) File(made).deleteSync();
      messenger.showSnackBar(SnackBar(content: Text('저장하지 못했습니다. $e')));
      if (mounted) setState(() => busy = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final c = AppleColors.of(context);
    return Scaffold(
      appBar: AppBar(title: const Text('저장')),
      body: SafeArea(
        child: ListView(
          padding: const EdgeInsets.all(16),
          children: [
            TextField(
              controller: input,
              decoration: const InputDecoration(labelText: '파일 이름'),
            ),
            const SizedBox(height: 8),
            Text('원본 파일은 그대로 두고 새 파일로 저장합니다.', style: TextStyle(color: c.sub, fontSize: 13)),
            const SizedBox(height: 16),
            if (busy) const LinearProgressIndicator(),
            const SizedBox(height: 8),
            FilledButton(onPressed: busy ? null : () => save(share: true), child: const Text('저장하고 공유')),
            const SizedBox(height: 8),
            OutlinedButton(onPressed: busy ? null : () => save(share: false), child: const Text('휴대폰에 저장만')),
          ],
        ),
      ),
    );
  }
}
