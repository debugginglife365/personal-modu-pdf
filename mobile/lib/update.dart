import 'dart:convert';
import 'dart:io';

import 'package:material_ui/material_ui.dart';
import 'package:modupdf_mobile/store.dart';

/// PC판과 같은 저장소를 쓰므로 휴대폰판 릴리스는 태그가 `mobile-v` 로 시작하고 latest 로 표시하지 않는다.
const _releases = 'https://api.github.com/repos/debugginglife365/personal-modu-pdf/releases?per_page=30';

bool newer(String a, String b) {
  final x = a.split('.').map(int.parse).toList(), y = b.split('.').map(int.parse).toList();
  for (var i = 0; i < 3; i++) {
    if (x[i] != y[i]) return x[i] > y[i];
  }
  return false;
}

Future<HttpClientResponse> _get(HttpClient client, String url) async {
  final request = await client.getUrl(Uri.parse(url));
  request.headers.set('user-agent', 'modupdf-mobile');
  return request.close().timeout(const Duration(seconds: 20));
}

/// 새 버전이 있으면 묻고 내려받아 설치 화면을 연다. [quiet] 면 새 버전이 있을 때만 알린다.
/// 설치 파일의 서명이 다르면 안드로이드가 설치를 거부한다.
Future<void> checkUpdate(BuildContext context, {bool quiet = false}) async {
  final messenger = ScaffoldMessenger.of(context);
  void say(String text) {
    if (!quiet) messenger.showSnackBar(SnackBar(content: Text(text)));
  }

  final client = HttpClient()..connectionTimeout = const Duration(seconds: 8);
  try {
    final current = (await native.invokeMethod<String>('version'))!;
    final response = await _get(client, _releases);
    if (response.statusCode != 200) return say('새 버전을 확인하지 못했습니다');
    String? version, url;
    for (final r in jsonDecode(await response.transform(utf8.decoder).join()) as List) {
      final tag = r['tag_name'] as String;
      if (!tag.startsWith('mobile-v') || r['draft'] == true) continue;
      final v = tag.substring(8);
      if (newer(v, version ?? current)) {
        for (final a in r['assets'] as List) {
          if ((a['name'] as String).endsWith('.apk')) {
            version = v;
            url = a['browser_download_url'] as String;
          }
        }
      }
    }
    if (version == null) return say('최신 버전입니다 ($current)');
    if (!context.mounted) return;
    final yes = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text('새 버전 $version'),
        content: Text('지금 버전은 $current 입니다. 내려받아 설치할까요?'),
        actions: [
          TextButton(onPressed: () => Navigator.pop(context, false), child: const Text('나중에')),
          FilledButton(onPressed: () => Navigator.pop(context, true), child: const Text('설치')),
        ],
      ),
    );
    if (yes != true) return;
    messenger.showSnackBar(const SnackBar(content: Text('내려받는 중')));
    final file = File('${await native.invokeMethod<String>('updatesDir')}/modupdf-$version.apk');
    final download = await _get(client, url!);
    if (download.statusCode != 200) return messenger.showSnackBar(const SnackBar(content: Text('내려받지 못했습니다'))).close();
    await download.pipe(file.openWrite());
    await native.invokeMethod('install', file.path);
  } on Exception {
    say('새 버전을 확인하지 못했습니다');
  } finally {
    client.close();
  }
}
