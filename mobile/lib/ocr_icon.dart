import 'package:material_ui/material_ui.dart';

/// PC판의 OCR 아이콘(ui/js/icons.js `ocr`)과 같은 그림.
class OcrIcon extends StatelessWidget {
  const OcrIcon({super.key, this.color});
  final Color? color;

  @override
  Widget build(BuildContext context) {
    final theme = IconTheme.of(context);
    return CustomPaint(size: Size.square(theme.size ?? 24), painter: _Painter(color ?? theme.color!));
  }
}

class _Painter extends CustomPainter {
  const _Painter(this.color);
  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    canvas.scale(size.width / 24);
    final path = Path()
      ..moveTo(4, 8)..lineTo(4, 5)..lineTo(7, 5)
      ..moveTo(17, 5)..lineTo(20, 5)..lineTo(20, 8)
      ..moveTo(20, 16)..lineTo(20, 19)..lineTo(17, 19)
      ..moveTo(7, 19)..lineTo(4, 19)..lineTo(4, 16)
      ..moveTo(8, 9)..lineTo(16, 9)
      ..moveTo(8, 12)..lineTo(16, 12)
      ..moveTo(8, 15)..lineTo(13, 15);
    canvas.drawPath(
      path,
      Paint()
        ..color = color
        ..style = PaintingStyle.stroke
        ..strokeWidth = 1.7
        ..strokeCap = StrokeCap.round
        ..strokeJoin = StrokeJoin.round,
    );
  }

  @override
  bool shouldRepaint(_Painter old) => old.color != color;
}
