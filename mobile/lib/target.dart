import 'package:modupdf_mobile/src/rust/api/doc.dart';
import 'package:modupdf_mobile/store.dart';

/// 편집 화면이 받는 것. 편집 화면은 [open] 으로 자기 복사본을 따로 열고 끝날 때 닫는다(취소하면 보던 문서는 그대로).
/// 화면은 새로 저장한 파일 경로를 pop 결과로 돌려주고, 저장하지 않았으면 null 을 돌려준다.
class Target {
  Target(this.path, this.password, this.page, this.store);
  final String path;
  final String? password;

  /// 보고 있던 쪽(0부터)
  final int page;
  final Store store;

  Future<PdfInfo> open() async {
    final reply = await openPdf(path: path, password: password);
    final doc = reply.doc;
    if (doc == null) throw Exception(reply.error ?? '열지 못했습니다');
    return doc;
  }

  String get stem => path.split('/').last.replaceFirst(RegExp(r'\.pdf$', caseSensitive: false), '');
}
