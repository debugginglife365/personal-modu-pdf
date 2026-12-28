// 기술 시험 화면(출시 화면 아님).
import 'dart:io';
import 'package:flutter/services.dart';
import 'package:flutter_tesseract_ocr/flutter_tesseract_ocr.dart';
import 'package:google_mlkit_text_recognition/google_mlkit_text_recognition.dart';
import 'package:material_ui/material_ui.dart';
import 'package:modupdf_mobile/src/rust/api/spike.dart';
import 'package:modupdf_mobile/src/rust/frb_generated.dart';
import 'package:path_provider/path_provider.dart';

Future<void> main() async {
  await RustLib.init();
  runApp(const MaterialApp(home: Spike()));
}

class Spike extends StatefulWidget {
  const Spike({super.key});
  @override
  State<Spike> createState() => _SpikeState();
}

class _SpikeState extends State<Spike> {
  final lines = <String>[];
  Uint8List? png;

  void log(String s) {
    debugPrint('SPIKE $s');
    setState(() => lines.add(s));
  }

  @override
  void initState() {
    super.initState();
    run();
  }

  Future<String> asset(String name, String dir) async {
    final b = await rootBundle.load('assets/spike/$name');
    final f = File('$dir/$name');
    await f.writeAsBytes(b.buffer.asUint8List());
    return f.path;
  }

  Future<void> run() async {
    final dir = (await getTemporaryDirectory()).path;
    final lib = await const MethodChannel('modupdf/native').invokeMethod<String>('libDir');
    final qpdf = '$lib/libqpdf_exec.so';
    final a = await runSpike(pdfPath: await asset('korean.pdf', dir), workDir: dir, qpdfPath: qpdf);
    a.lines.forEach(log);
    setState(() => png = a.png);
    // 글자 정보가 없는 스캔 PDF를 그려 OCR 두 종류에 같은 그림을 넣는다
    final scan = await runSpike(pdfPath: await asset('scan.pdf', dir), workDir: dir, qpdfPath: qpdf);
    final img = File('$dir/scan.png');
    await img.writeAsBytes(scan.png);
    try {
      final t = Stopwatch()..start();
      final r = TextRecognizer(script: TextRecognitionScript.korean);
      final out = await r.processImage(InputImage.fromFilePath(img.path));
      await r.close();
      log('ML Kit ${t.elapsedMilliseconds}ms: ${out.text.replaceAll('\n', ' | ')}');
    } catch (e) {
      log('ML Kit 실패: $e');
    }
    try {
      final t = Stopwatch()..start();
      final out = await FlutterTesseractOcr.extractText(img.path, language: 'kor+eng');
      log('Tesseract ${t.elapsedMilliseconds}ms: ${out.replaceAll('\n', ' | ')}');
    } catch (e) {
      log('Tesseract 실패: $e');
    }
    log('끝');
  }

  @override
  Widget build(BuildContext context) => Scaffold(
        appBar: AppBar(title: const Text('기술 시험')),
        body: ListView(padding: const EdgeInsets.all(12), children: [
          for (final l in lines) Padding(padding: const EdgeInsets.only(bottom: 8), child: Text(l)),
          if (png != null && png!.isNotEmpty) Image.memory(png!),
        ]),
      );
}
