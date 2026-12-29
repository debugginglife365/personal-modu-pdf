import 'package:material_ui/material_ui.dart';

/// 저장하지 않은 작업이 있으면 뒤로 가기 전에 묻는다. 저장한 뒤의 pop 은 막지 않는다.
class Guard extends StatelessWidget {
  const Guard({super.key, required this.dirty, required this.child, this.busy});
  final bool dirty;

  /// 작업 중이면 이 안내만 보여 주고 나가지 않는다
  final String? busy;
  final Widget child;

  @override
  Widget build(BuildContext context) => PopScope(
    canPop: !dirty && busy == null,
    onPopInvokedWithResult: (didPop, _) async {
      if (didPop) return;
      if (busy != null) {
        ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(busy!)));
        return;
      }
      final leave = await showDialog<bool>(
        context: context,
        builder: (context) => AlertDialog(
          title: const Text('저장하지 않고 나갈까요?'),
          content: const Text('지금 나가면 이 화면에서 한 작업이 사라집니다.'),
          actions: [
            TextButton(onPressed: () => Navigator.pop(context, true), child: const Text('버리고 나가기')),
            FilledButton(onPressed: () => Navigator.pop(context, false), child: const Text('계속 편집')),
          ],
        ),
      );
      if (leave == true && context.mounted) Navigator.pop(context);
    },
    child: child,
  );
}
