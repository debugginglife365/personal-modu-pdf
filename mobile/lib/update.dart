import 'dart:convert';
import 'dart:io';

import 'package:material_ui/material_ui.dart';
import 'package:modupdf_mobile/store.dart';

/// GitHub API 는 로그인 없이 IP당 시간당 60회라 쓰지 않는다(같은 와이파이를 쓰면 금방 막힌다).
/// 릴리스 `android-update` 의 version.txt 를 내려받는다. tools/release.sh 가 올린다.
const _downloads = 'https://github.com/debugginglife365/personal-modu-pdf/releases/download';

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
    final response = await _get(client, '$_downloads/android-update/version.txt');
    if (response.statusCode != 200) return say('새 버전을 확인하지 못했습니다');
    final version = (await response.transform(utf8.decoder).join()).trim();
    if (!RegExp(r'^\d+\.\d+\.\d+$').hasMatch(version)) return say('새 버전을 확인하지 못했습니다');
    if (!newer(version, current)) return say('최신 버전입니다 ($current)');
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
    final download = await _get(client, '$_downloads/mobile-v$version/modupdf-mobile-$version.apk');
    if (download.statusCode != 200) return messenger.showSnackBar(const SnackBar(content: Text('내려받지 못했습니다'))).close();
    await download.pipe(file.openWrite());
    await native.invokeMethod('install', file.path);
  } on Exception {
    say('새 버전을 확인하지 못했습니다');
  } finally {
    client.close();
  }
}
