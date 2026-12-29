import 'package:material_ui/material_ui.dart';
import 'package:modupdf_mobile/apple_theme.dart';
import 'package:modupdf_mobile/home.dart';
import 'package:modupdf_mobile/src/rust/frb_generated.dart';
import 'package:modupdf_mobile/store.dart';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  await RustLib.init();
  runApp(ModuPdfApp(await Store.load()));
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
