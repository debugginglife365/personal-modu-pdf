import 'package:material_ui/material_ui.dart';

/// 편집 화면에서 쪽 넘기기
class PageSwitch extends StatelessWidget {
  const PageSwitch(this.index, this.count, this.onChange, {super.key});
  final int index, count;
  final ValueChanged<int> onChange;

  @override
  Widget build(BuildContext context) => Row(
    mainAxisAlignment: MainAxisAlignment.center,
    children: [
      IconButton(
        tooltip: '앞 쪽',
        icon: const Icon(Icons.chevron_left),
        onPressed: index > 0 ? () => onChange(index - 1) : null,
      ),
      Text('${index + 1} / $count'),
      IconButton(
        tooltip: '다음 쪽',
        icon: const Icon(Icons.chevron_right),
        onPressed: index < count - 1 ? () => onChange(index + 1) : null,
      ),
    ],
  );
}
