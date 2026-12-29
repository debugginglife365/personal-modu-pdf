import 'dart:convert';

import 'package:flutter_rust_bridge/flutter_rust_bridge_for_generated.dart' show Uint64List;
import 'package:material_ui/material_ui.dart';
import 'package:modupdf_mobile/apple_theme.dart';
import 'package:modupdf_mobile/form.dart';
import 'package:modupdf_mobile/results.dart';
import 'package:modupdf_mobile/save_screen.dart';
import 'package:modupdf_mobile/src/rust/api/doc.dart';
import 'package:modupdf_mobile/src/rust/api/extra.dart';
import 'package:modupdf_mobile/store.dart';
import 'package:modupdf_mobile/target.dart';

/// PC판의 나머지 도구. 각 항목은 새 파일을 만들고, 만든 파일 경로를 화면의 pop 결과로 돌려준다.
class MoreTools extends StatelessWidget {
  const MoreTools(this.target, {super.key});
  final Target target;

  void _say(BuildContext context, Object e) =>
      ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text('$e')));

  void _done(BuildContext context, String? path) {
    if (path != null && context.mounted) Navigator.pop(context, path);
  }

  Future<void> _busy(BuildContext context, Future<void> Function() work) async {
    showDialog<void>(
      context: context,
      barrierDismissible: false,
      builder: (_) => const Center(child: CircularProgressIndicator()),
    );
    try {
      await work();
    } finally {
      if (context.mounted) Navigator.of(context, rootNavigator: true).pop();
    }
  }

  /// PDF 하나를 만드는 작업
  Future<void> _one(BuildContext context, String suffix, Future<void> Function(PdfInfo doc, String path) write) async {
    final PdfInfo doc;
    try {
      doc = await target.open();
    } catch (e) {
      if (context.mounted) _say(context, e);
      return;
    }
    final String? saved;
    try {
      if (!context.mounted) return;
      saved = await saveScreen(
        context,
        store: target.store,
        suggestedName: '${target.stem}_$suffix',
        write: (path) => write(doc, path),
      );
    } finally {
      await closePdf(doc: doc.id);
    }
    if (context.mounted) _done(context, saved);
  }

  /// 파일 여러 개를 만드는 작업
  Future<void> _many(BuildContext context, Future<List<String>> Function(PdfInfo doc, String dir) make) async {
    try {
      final dir = (await native.invokeMethod<String>('workDir'))!;
      if (!context.mounted) return;
      var files = <String>[];
      await _busy(context, () async {
        final doc = await target.open();
        try {
          files = await make(doc, dir);
        } finally {
          await closePdf(doc: doc.id);
        }
      });
      if (!context.mounted) return;
      if (files.isEmpty) return _say(context, '만들 파일이 없습니다');
      _done(context, await showResults(context, files, target.store.docsDir));
    } catch (e) {
      if (context.mounted) _say(context, e);
    }
  }

  Future<void> _withSettings(BuildContext context, String suffix, Map<String, Object> options) =>
      _one(context, suffix, (doc, path) => saveWith(doc: doc.id, path: path, optionsJson: jsonEncode(options)));

  Future<void> split(BuildContext context) async {
    final a = await ask(context, '나누기', const [
      Field.choice('kind', '방법', {
        '범위': 'ranges',
        '몇 쪽씩': 'every_n',
        '한 쪽씩': 'single',
        '크기': 'max_size',
        '목차': 'chapters',
      }),
      Field.text('value', '범위(예 1-3,4-6), 쪽 수, 또는 MB'),
    ]);
    if (a == null || !context.mounted) return;
    final kind = a['kind'] as String, value = (a['value'] as String).trim();
    final spec = <String, Object>{'kind': kind};
    if (kind == 'ranges') spec['ranges'] = value;
    if (kind == 'every_n') spec['n'] = int.tryParse(value) ?? 1;
    if (kind == 'max_size') spec['maxBytes'] = ((double.tryParse(value) ?? 5) * 1024 * 1024).round();
    if (kind == 'chapters') spec['level'] = 1;
    await _many(context, (doc, dir) => splitDocument(doc: doc.id, specJson: jsonEncode(spec), dir: dir));
  }

  Future<void> watermark(BuildContext context) async {
    final a = await ask(context, '워터마크', const [
      Field.text('text', '글자', '사본'),
      Field.choice('opacity', '진하기', {'연하게': .15, '보통': .25, '진하게': .45}),
      Field.choice('angle', '방향', {'비스듬히': 45, '가로': 0}),
    ]);
    if (a == null || !context.mounted || (a['text'] as String).trim().isEmpty) return;
    await _withSettings(context, '워터마크', {
      'watermark': {
        'text': a['text']!,
        'fontSizePt': 60,
        'color': '#888888',
        'opacity': a['opacity']!,
        'angleDeg': a['angle']!,
      },
    });
  }

  Future<void> pageNumbers(BuildContext context) async {
    final a = await ask(context, '쪽 번호', const [
      Field.choice('position', '위치', {
        '아래 가운데': 'bottom_center',
        '아래 오른쪽': 'bottom_right',
        '아래 왼쪽': 'bottom_left',
        '위 가운데': 'top_center',
        '위 오른쪽': 'top_right',
      }),
      Field.choice('format', '모양', {'1 / 10': '{n} / {total}', '1': '{n}', '- 1 -': '- {n} -'}),
      Field.text('start', '시작 번호', '1'),
    ]);
    if (a == null || !context.mounted) return;
    await _withSettings(context, '쪽번호', {
      'pageNumbers': {
        'position': a['position']!,
        'format': a['format']!,
        'startAt': int.tryParse(a['start'] as String) ?? 1,
      },
    });
  }

  Future<void> restrict(BuildContext context) async {
    final a = await ask(context, '인쇄·복사 제한', const [
      Field.choice('print', '인쇄', {'막기': false, '허용': true}),
      Field.choice('copy', '글자 복사', {'막기': false, '허용': true}),
      Field.choice('edit', '편집', {'막기': false, '허용': true}),
      Field.text('owner', '권한 암호(제한을 풀 때 필요)'),
    ]);
    if (a == null || !context.mounted) return;
    if ((a['owner'] as String).isEmpty) return _say(context, '권한 암호를 입력하세요');
    await _withSettings(context, '제한', {
      'permissions': {'allowPrint': a['print']!, 'allowCopy': a['copy']!, 'allowEdit': a['edit']!},
      'password': {'user': '', 'owner': a['owner']!},
    });
  }

  Future<void> info(BuildContext context) async {
    final List<String> v;
    try {
      final doc = await target.open();
      try {
        v = await documentInfo(doc: doc.id);
      } finally {
        await closePdf(doc: doc.id);
      }
    } catch (e) {
      if (context.mounted) _say(context, e);
      return;
    }
    if (!context.mounted) return;
    final a = await ask(context, '문서 정보', [
      Field.text('title', '제목', v[0]),
      Field.text('author', '작성자', v[1]),
      Field.text('subject', '주제', v[2]),
      Field.text('keywords', '키워드', v[3]),
    ]);
    if (a == null || !context.mounted) return;
    await _withSettings(context, '정보', {'info': a});
  }

  Future<void> paper(BuildContext context) async {
    final a = await ask(context, '용지·배율 바꾸기', const [
      Field.choice('paper', '용지', {'A4': 'a4', 'A3': 'a3', 'A5': 'a5', 'Letter': 'letter', '그대로': 'keep'}),
      Field.text('scale', '배율(%)', '100'),
    ]);
    if (a == null || !context.mounted) return;
    await _one(
      context,
      '용지',
      (doc, path) => resizePages(
        doc: doc.id,
        path: path,
        paper: a['paper'] as String,
        scalePct: double.tryParse(a['scale'] as String) ?? 100,
      ),
    );
  }

  Future<void> layout(BuildContext context, {required bool combine}) async {
    final a = await ask(context, combine ? '여러 쪽 모아찍기' : '한 쪽을 구역별로 나누기', const [
      Field.choice('grid', '모양', {'가로 2': '2x1', '세로 2': '1x2', '4칸': '2x2', '6칸': '3x2', '9칸': '3x3'}),
    ]);
    if (a == null || !context.mounted) return;
    final g = (a['grid'] as String).split('x').map(int.parse).toList();
    await _one(
      context,
      combine ? '모아찍기' : '구역',
      (doc, path) => combine
          ? nup(doc: doc.id, path: path, cols: g[0], rows: g[1], landscape: g[0] > g[1])
          : splitRegions(doc: doc.id, path: path, cols: g[0], rows: g[1]),
    );
  }

  Uint64List _ids(PdfInfo doc, bool all) => Uint64List.fromList(
    all ? [for (final p in doc.pages) p.id] : [doc.pages[target.page.clamp(0, doc.pages.length - 1)].id],
  );

  Future<void> crop(BuildContext context) async {
    final a = await ask(context, '여백 자르기', const [
      Field.choice('pct', '네 변에서 잘라낼 비율', {'3%': .03, '5%': .05, '10%': .1, '15%': .15, '20%': .2}),
      Field.choice('all', '대상', {'모든 쪽': true, '지금 쪽': false}),
    ]);
    if (a == null || !context.mounted) return;
    final m = a['pct'] as double;
    await _one(context, '자르기', (doc, path) async {
      await cropPages(doc: doc.id, ids: _ids(doc, a['all'] as bool), left: m, top: m, right: m, bottom: m);
      await saveWith(doc: doc.id, path: path, optionsJson: '{}');
    });
  }

  Future<void> enhance(BuildContext context) async {
    final a = await ask(context, '스캔 보정', const [
      Field.choice('mode', '방식', {'선명하게': 'sharp', '흑백': 'gray', '글자만 진하게': 'bw', '밝게': 'bright'}),
      Field.choice('all', '대상', {'모든 쪽': true, '지금 쪽': false}),
    ]);
    if (a == null || !context.mounted) return;
    final mode = a['mode'] as String;
    await _one(context, '보정', (doc, path) async {
      await adjustPages(
        doc: doc.id,
        ids: _ids(doc, a['all'] as bool),
        brightness: mode == 'bright' ? .15 : .03,
        contrast: mode == 'bright' ? .05 : .2,
        grayscale: mode == 'gray' || mode == 'bw',
        threshold: mode == 'bw',
      );
      await saveWith(doc: doc.id, path: path, optionsJson: '{}');
    });
  }

  Future<void> deskew(BuildContext context) => _one(context, '바로잡기', (doc, path) async {
    final fixed = await deskewPages(doc: doc.id, ids: _ids(doc, true));
    if (fixed == 0) throw Exception('기울어진 스캔 쪽이 없습니다');
    await saveWith(doc: doc.id, path: path, optionsJson: '{}');
  });

  Future<void> overlay(BuildContext context) async {
    final picked = await native.invokeMethod<List<Object?>>('pickMany');
    final other = picked?.cast<String>().where((p) => p.toLowerCase().endsWith('.pdf')).firstOrNull;
    if (other == null || !context.mounted) return;
    final a = await ask(context, '다른 PDF 겹쳐 넣기', const [
      Field.choice('under', '위치', {'위에': false, '아래에': true}),
      Field.choice('first', '대상', {'모든 쪽': false, '첫 쪽만': true}),
    ]);
    if (a == null || !context.mounted) return;
    await _withSettings(context, '겹침', {
      'stamp': {'path': other, 'page': 1, 'under': a['under']!, 'firstOnly': a['first']!},
    });
  }

  Future<void> images(BuildContext context) async {
    final a = await ask(context, '그림으로 저장', const [
      Field.choice('what', '무엇을', {'쪽을 그림으로': 'pages', '들어 있는 그림 꺼내기': 'embedded'}),
      Field.choice('dpi', '선명도', {'보통': 150, '선명': 300}),
    ]);
    if (a == null || !context.mounted) return;
    await _many(
      context,
      (doc, dir) => a['what'] == 'pages'
          ? exportPageImages(doc: doc.id, dir: dir, dpi: a['dpi'] as int)
          : extractEmbeddedImages(doc: doc.id, dir: dir),
    );
  }

  Future<void> export(BuildContext context, {required bool excel}) => _many(context, (doc, dir) async {
    final path = '$dir/${target.stem}.${excel ? 'xlsx' : 'txt'}';
    if (excel) {
      await tablesToExcel(doc: doc.id, path: path);
    } else {
      await exportText(doc: doc.id, path: path);
    }
    return [path];
  });

  Future<void> compare(BuildContext context) async {
    final picked = await native.invokeMethod<List<Object?>>('pickMany');
    final other = picked?.cast<String>().where((p) => p.toLowerCase().endsWith('.pdf')).firstOrNull;
    if (other == null || !context.mounted) return;
    try {
      final doc = await target.open();
      var lines = <String>[];
      try {
        lines = await compareFiles(a: doc.id, otherPath: other);
      } finally {
        await closePdf(doc: doc.id);
      }
      if (!context.mounted) return;
      await Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => _Compare(lines)));
    } catch (e) {
      if (context.mounted) _say(context, e);
    }
  }

  Future<void> batch(BuildContext context) async {
    final picked = await native.invokeMethod<List<Object?>>('pickMany');
    final files = picked?.cast<String>().where((p) => p.toLowerCase().endsWith('.pdf')).toList() ?? [];
    if (files.isEmpty || !context.mounted) return;
    final a = await ask(context, '${files.length}개 파일 일괄 처리', const [
      Field.choice('job', '작업', {'압축': 'compress', '숨은 정보 제거': 'strip', '워터마크': 'mark', '암호 걸기': 'lock'}),
      Field.text('value', '워터마크 글자 또는 암호'),
    ]);
    if (a == null || !context.mounted) return;
    final value = a['value'] as String;
    if ((a['job'] == 'mark' || a['job'] == 'lock') && value.isEmpty) return _say(context, '글자 또는 암호를 입력하세요');
    final options = switch (a['job']) {
      'compress' => {
        'compress': {'imageDpi': 150, 'jpegQuality': 70},
      },
      'strip' => {'stripHidden': true, 'stripAnnotations': true},
      'mark' => {
        'watermark': {'text': value, 'fontSizePt': 60, 'color': '#888888', 'opacity': .25, 'angleDeg': 45},
      },
      _ => {
        'password': {'user': value, 'owner': value},
      },
    };
    try {
      final dir = (await native.invokeMethod<String>('workDir'))!;
      if (!context.mounted) return;
      var out = <String>[];
      await _busy(context, () async {
        out = await batchFiles(paths: files, optionsJson: jsonEncode(options), suffix: '_처리', dir: dir);
      });
      if (context.mounted) _done(context, await showResults(context, out, target.store.docsDir));
    } catch (e) {
      if (context.mounted) _say(context, e);
    }
  }

  @override
  Widget build(BuildContext context) {
    final c = AppleColors.of(context);
    Widget head(String text) => Padding(
      padding: const EdgeInsets.fromLTRB(4, 16, 4, 6),
      child: Text(
        text,
        style: TextStyle(color: c.sub, fontWeight: FontWeight.w700),
      ),
    );
    Widget tool(IconData icon, String title, Future<void> Function() run) => Card(
      child: ListTile(leading: Icon(icon), title: Text(title), onTap: run),
    );
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        head('나누기·모양'),
        tool(Icons.call_split, '파일 나누기', () => split(context)),
        tool(Icons.aspect_ratio, '용지·배율 바꾸기', () => paper(context)),
        tool(Icons.grid_on_outlined, '한 쪽을 구역별로 나누기', () => layout(context, combine: false)),
        tool(Icons.dashboard_outlined, '여러 쪽 모아찍기', () => layout(context, combine: true)),
        tool(Icons.crop, '여백 자르기', () => crop(context)),
        head('꾸미기·보정'),
        tool(Icons.branding_watermark_outlined, '워터마크', () => watermark(context)),
        tool(Icons.pin_outlined, '쪽 번호', () => pageNumbers(context)),
        tool(Icons.layers_outlined, '다른 PDF 겹쳐 넣기', () => overlay(context)),
        tool(Icons.auto_fix_high_outlined, '스캔 보정', () => enhance(context)),
        tool(Icons.straighten, '기울어진 스캔 바로잡기', () => deskew(context)),
        head('꺼내기·변환'),
        tool(Icons.image_outlined, '그림으로 저장·그림 꺼내기', () => images(context)),
        tool(Icons.notes, '글자만 저장(txt)', () => export(context, excel: false)),
        tool(Icons.table_chart_outlined, '표를 Excel 로', () => export(context, excel: true)),
        head('관리'),
        tool(Icons.print_outlined, '인쇄', () async {
          if (target.password != null) return _say(context, '암호 문서는 암호를 해제해 새로 저장한 뒤 인쇄해 주세요');
          await native.invokeMethod('print', target.path);
        }),
        tool(Icons.info_outline, '문서 정보', () => info(context)),
        tool(Icons.no_encryption_gmailerrorred_outlined, '인쇄·복사 제한', () => restrict(context)),
        tool(Icons.compare_arrows, '두 문서 비교', () => compare(context)),
        tool(Icons.library_books_outlined, '여러 파일 일괄 처리', () => batch(context)),
      ],
    );
  }
}

class _Compare extends StatelessWidget {
  const _Compare(this.lines);
  final List<String> lines;

  @override
  Widget build(BuildContext context) => Scaffold(
    appBar: AppBar(title: const Text('비교 결과')),
    body: SafeArea(
      child: ListView(
        padding: const EdgeInsets.all(16),
        children: [
          Text(lines.first, style: const TextStyle(fontWeight: FontWeight.w700)),
          const SizedBox(height: 12),
          for (final line in lines.skip(1)) Card(child: ListTile(title: Text(describe(line)))),
        ],
      ),
    ),
  );
}

/// 엔진의 비교 행(JSON)을 한 줄 설명으로
String describe(String json) {
  final r = jsonDecode(json) as Map<String, dynamic>;
  final status = '${r['status']}';
  final label = const {'same': '같음', 'changed': '바뀜', 'added': '늘어남', 'removed': '빠짐'}[status] ?? status;
  String page(Object? v) => v == null ? '없음' : '$v쪽';
  return '${page(r['a'])} → ${page(r['b'])}: $label';
}
