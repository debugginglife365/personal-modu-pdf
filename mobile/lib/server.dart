import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:modupdf_mobile/store.dart';

const serverUrl = String.fromEnvironment('OCR_SERVER', defaultValue: 'https://ocr.life-debugging.com');

class ServerError implements Exception {
  ServerError(this.message);
  final String message;
  @override
  String toString() => message;
}

/// 서버 정밀 OCR 은 공개판에서 끈다. 다시 켜려면 --dart-define=SERVER_OCR=true
const serverEnabled = bool.fromEnvironment('SERVER_OCR');

/// 집 GPU 서버. 초대 코드로 받은 기기 열쇠는 Keystore 로 암호화해 둔다.
class Server {
  Server._(this._file, this._key, this.role);
  final File _file;
  String? _key;

  /// null = 등록 안 함, 'user', 'admin'
  String? role;

  static Future<Server> load(Store store) async {
    final file = File('${store.docsDir}/server.key');
    String? key, role;
    if (file.existsSync()) {
      final plain = await native.invokeMethod<Uint8List>('unseal', await file.readAsBytes());
      if (plain != null) {
        final j = jsonDecode(utf8.decode(plain)) as Map<String, dynamic>;
        key = j['key'] as String;
        role = j['role'] as String;
      }
    }
    return Server._(file, key, role);
  }

  Future<dynamic> _call(String method, String path, {Object? json, List<int>? bytes, Duration? wait}) async {
    final client = HttpClient()..connectionTimeout = const Duration(seconds: 10);
    try {
      final request = await client.openUrl(method, Uri.parse('$serverUrl$path'));
      if (_key != null) request.headers.set('authorization', 'Bearer $_key');
      final body = json != null ? utf8.encode(jsonEncode(json)) : bytes;
      if (body != null) {
        request.headers.contentType = json != null ? ContentType.json : ContentType('image', 'jpeg');
        request.contentLength = body.length;
        request.add(body);
      }
      final response = await request.close().timeout(wait ?? const Duration(seconds: 20));
      final text = await response.transform(utf8.decoder).join();
      final data = jsonDecode(text);
      if (response.statusCode != 200) {
        throw ServerError(data is Map && data['error'] != null ? '${data['error']}' : '서버 오류 ${response.statusCode}');
      }
      return data;
    } on ServerError {
      rethrow;
    } catch (_) {
      throw ServerError('서버에 연결하지 못했습니다');
    } finally {
      client.close(force: true);
    }
  }

  Future<void> redeem(String code) async {
    final j = await _call(
      'POST',
      '/v1/redeem',
      json: {'code': code.trim().toUpperCase(), 'device': await native.invokeMethod<String>('model')},
    ) as Map<String, dynamic>;
    _key = j['key'] as String;
    role = j['role'] as String;
    final sealed = await native.invokeMethod<Uint8List>(
      'seal',
      Uint8List.fromList(utf8.encode(jsonEncode({'key': _key, 'role': role}))),
    );
    await _file.writeAsBytes(sealed!);
  }

  void forget() {
    _key = null;
    role = null;
    if (_file.existsSync()) _file.deleteSync();
  }

  /// 줄 대신 덩어리를 돌려주므로 여러 줄이면 높이를 나눠 쓴다
  Future<List<List<Object>>> ocr(Uint8List jpeg) async {
    final j = await _call('POST', '/v1/ocr', bytes: jpeg, wait: const Duration(minutes: 3)) as Map<String, dynamic>;
    final lines = <List<Object>>[];
    for (final b in j['blocks'] as List) {
      final parts = (b['text'] as String).split('\n').where((t) => t.trim().isNotEmpty).toList();
      final height = (b['h'] as num).toDouble() / (parts.isEmpty ? 1 : parts.length);
      for (var i = 0; i < parts.length; i++) {
        lines.add([
          parts[i],
          (b['x'] as num).toDouble(),
          (b['y'] as num) + height * i,
          (b['w'] as num).toDouble(),
          height,
        ]);
      }
    }
    return lines;
  }

  Future<String> invite(String name) async =>
      (await _call('POST', '/v1/admin/invites', json: {'name': name}) as Map<String, dynamic>)['code'] as String;

  Future<List<Map<String, dynamic>>> devices() async =>
      (await _call('GET', '/v1/admin/devices') as List).cast<Map<String, dynamic>>();

  Future<void> revoke(Object id) => _call('POST', '/v1/admin/revoke', json: {'id': id});
}
