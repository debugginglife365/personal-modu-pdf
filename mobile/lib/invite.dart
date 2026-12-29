import 'package:material_ui/material_ui.dart';
import 'package:modupdf_mobile/apple_theme.dart';
import 'package:modupdf_mobile/server.dart';
import 'package:modupdf_mobile/store.dart';

/// 서버 정밀 OCR 등록. 관리자 기기에는 초대 코드 만들기와 기기 관리가 보인다.
class InviteScreen extends StatefulWidget {
  const InviteScreen(this.store, {super.key});
  final Store store;

  @override
  State<InviteScreen> createState() => _InviteScreenState();
}

class _InviteScreenState extends State<InviteScreen> {
  final code = TextEditingController(), name = TextEditingController();
  Server? server;
  List<Map<String, dynamic>> devices = [];
  bool busy = false;

  @override
  void initState() {
    super.initState();
    Server.load(widget.store).then((s) {
      if (!mounted) return;
      setState(() => server = s);
      if (s.role == 'admin') run(refresh);
    });
  }

  @override
  void dispose() {
    code.dispose();
    name.dispose();
    super.dispose();
  }

  Future<void> run(Future<void> Function() work) async {
    final messenger = ScaffoldMessenger.of(context);
    setState(() => busy = true);
    try {
      await work();
    } on ServerError catch (e) {
      messenger.showSnackBar(SnackBar(content: Text(e.message)));
    }
    if (mounted) setState(() => busy = false);
  }

  Future<void> refresh() async => devices = await server!.devices();

  Future<void> invite() async {
    final who = name.text.trim();
    if (who.isEmpty) return;
    final made = await server!.invite(who);
    name.clear();
    await native.invokeMethod(
      'shareText',
      '모두의 PDF 초대 코드: $made\n'
          '앱 설치: https://github.com/debugginglife365/personal-modu-pdf/releases\n'
          '(이름이 "모두의 PDF 안드로이드" 인 항목의 apk 파일)\n'
          '앱 오른쪽 위 ⋯ → 서버 정밀 OCR 에 코드를 넣어 주세요. 72시간 안에 한 번만 쓸 수 있습니다.',
    );
    await refresh();
  }

  Future<void> revoke(Map<String, dynamic> device) async {
    final yes = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: const Text('사용 중지'),
        content: Text('${device['name']} 기기는 더 이상 서버 OCR을 쓸 수 없습니다.'),
        actions: [
          TextButton(onPressed: () => Navigator.pop(context, false), child: const Text('취소')),
          FilledButton(onPressed: () => Navigator.pop(context, true), child: const Text('중지')),
        ],
      ),
    );
    if (yes != true) return;
    await run(() async {
      await server!.revoke(device['id'] as Object);
      await refresh();
    });
  }

  @override
  Widget build(BuildContext context) {
    final c = AppleColors.of(context);
    final s = server;
    Widget note(String text) => Padding(
      padding: const EdgeInsets.symmetric(vertical: 8),
      child: Text(text, style: TextStyle(color: c.sub, fontSize: 13)),
    );
    return Scaffold(
      appBar: AppBar(title: const Text('서버 정밀 OCR')),
      body: SafeArea(
        child: ListView(
          padding: const EdgeInsets.all(16),
          children: [
            if (busy || s == null) const LinearProgressIndicator(),
            if (s != null && s.role == null) ...[
              note('초대 코드를 받은 사람만 쓸 수 있습니다. 쓰면 그 쪽의 그림이 서버로 전송되고, 인식 후 바로 지웁니다.'),
              TextField(
                controller: code,
                textCapitalization: TextCapitalization.characters,
                decoration: const InputDecoration(labelText: '초대 코드'),
              ),
              const SizedBox(height: 12),
              FilledButton(
                onPressed: busy
                    ? null
                    : () => run(() async {
                        await s.redeem(code.text);
                        if (s.role == 'admin') await refresh();
                      }),
                child: const Text('등록'),
              ),
            ],
            if (s != null && s.role != null) ...[
              note(s.role == 'admin' ? '관리자 기기로 등록되어 있습니다.' : '등록되어 있습니다. 글자 인식에서 "서버 정밀"을 고를 수 있습니다.'),
              if (s.role == 'admin') ...[
                TextField(
                  controller: name,
                  decoration: const InputDecoration(labelText: '받는 사람 이름'),
                ),
                const SizedBox(height: 12),
                FilledButton.icon(
                  onPressed: busy ? null : () => run(invite),
                  icon: const Icon(Icons.send_outlined),
                  label: const Text('초대 코드 만들어 보내기'),
                ),
                const SizedBox(height: 16),
                for (final d in devices)
                  Card(
                    child: ListTile(
                      title: Text('${d['name']}'),
                      subtitle: Text('${d['revoked'] == true || d['revoked'] == 1 ? '중지됨' : '사용 중'}, ${d['count']}쪽'),
                      trailing: d['role'] == 'admin' || d['revoked'] == true || d['revoked'] == 1
                          ? null
                          : IconButton(tooltip: '사용 중지', icon: const Icon(Icons.block), onPressed: () => revoke(d)),
                    ),
                  ),
              ],
              TextButton(onPressed: () => setState(s.forget), child: const Text('이 기기에서 등록 지우기')),
            ],
          ],
        ),
      ),
    );
  }
}
