import 'dart:convert';
import 'dart:io';

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

const native = MethodChannel('modupdf/native');

class Recent {
  Recent(this.path, this.pages, this.size, this.opened);
  final String path;
  final int pages, size;
  final DateTime opened;

  String get name => path.split('/').last;

  Map<String, Object> toJson() => {'path': path, 'pages': pages, 'size': size, 'opened': opened.toIso8601String()};

  static Recent fromJson(Map<String, dynamic> j) =>
      Recent(j['path'] as String, j['pages'] as int, j['size'] as int, DateTime.parse(j['opened'] as String));
}

/// 최근 문서와 테마. 앱 안 파일 하나에 저장한다.
class Store extends ChangeNotifier {
  Store(this._file);
  final File _file;

  /// 앱 안 문서 폴더
  String get docsDir => _file.parent.path;
  List<Recent> recent = [];
  ThemeMode theme = ThemeMode.system;

  static Future<Store> load() async {
    final docs = await native.invokeMethod<String>('docsDir');
    final store = Store(File('$docs/recent.json'));
    try {
      final j = jsonDecode(await store._file.readAsString()) as Map<String, dynamic>;
      store.theme = ThemeMode.values[j['theme'] as int];
      store.recent = [for (final r in j['recent'] as List) Recent.fromJson(r as Map<String, dynamic>)]
          .where((r) => File(r.path).existsSync())
          .toList();
    } on Exception {
      // 처음 실행
    }
    return store;
  }

  void _save() {
    _file.writeAsStringSync(jsonEncode({'theme': theme.index, 'recent': recent}));
    notifyListeners();
  }

  void opened(String path, int pages) {
    recent.removeWhere((r) => r.path == path);
    recent.insert(0, Recent(path, pages, File(path).lengthSync(), DateTime.now()));
    _save();
  }

  /// 앱 안에 복사해 둔 파일까지 지운다. 보낸 쪽의 원본은 그대로다.
  void remove(Recent r) {
    recent.remove(r);
    final file = File(r.path);
    if (file.existsSync()) file.deleteSync();
    final original = File('${r.path}.orig');
    if (original.existsSync()) original.deleteSync();
    _save();
  }

  void setTheme(ThemeMode mode) {
    theme = mode;
    _save();
  }
}
