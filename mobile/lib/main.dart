import 'dart:io';

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:modupdf_mobile/apple_theme.dart';
import 'package:modupdf_mobile/home.dart';
import 'package:modupdf_mobile/src/rust/api/save.dart';
import 'package:modupdf_mobile/src/rust/frb_generated.dart';
import 'package:modupdf_mobile/store.dart';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  await RustLib.init();
  final store = await Store.load();
  await initEngine(libDir: (await native.invokeMethod<String>('libDir'))!, fontDir: await engineFonts(store));
  runApp(ModuPdfApp(store));
}

/// PDF 에 넣는 한글 글꼴을 앱 폴더에 풀어 둔다(엔진은 파일로 읽는다)
Future<String> engineFonts(Store store) async {
  final dir = Directory('${store.docsDir}/fonts')..createSync(recursive: true);
  for (final name in ['NanumGothic.ttf', 'NanumGothicBold.ttf']) {
    final file = File('${dir.path}/$name');
    if (file.existsSync()) continue;
    final data = await rootBundle.load('assets/engine-fonts/$name');
    await file.writeAsBytes(data.buffer.asUint8List(data.offsetInBytes, data.lengthInBytes), flush: true);
  }
  return dir.path;
}

class ModuPdfApp extends StatelessWidget {
  const ModuPdfApp(this.store, {super.key});
  final Store store;

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: store,
    builder: (context, _) => MaterialApp(
      title: '모두의 PDF',
      debugShowCheckedModeBanner: false,
      theme: appleTheme(Brightness.light),
      darkTheme: appleTheme(Brightness.dark),
      themeMode: store.theme,
      home: HomeScreen(store),
    ),
  );
}
