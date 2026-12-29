// design-kit: 애플 감성 공통 테마. 고칠 때는 design-kit에서 고치고 sync.py로 복사한다.
import 'package:material_ui/material_ui.dart';

const appleFont = 'Pretendard';

/// 화면 맨 위의 큰 제목
const appleLargeTitle = TextStyle(fontFamily: appleFont, fontSize: 30, fontWeight: FontWeight.w800, letterSpacing: -.9);

/// 화면 아래에 떠 있는 둥근 탭 막대. `AppleTabBar(child: NavigationBar(...))`
class AppleTabBar extends StatelessWidget {
  const AppleTabBar({super.key, required this.child});

  final Widget child;

  @override
  Widget build(BuildContext context) {
    final c = AppleColors.of(context);
    final isDark = Theme.of(context).brightness == Brightness.dark;
    return SafeArea(
      top: false,
      child: Container(
        margin: const EdgeInsets.fromLTRB(14, 6, 14, 10),
        decoration: BoxDecoration(
          borderRadius: BorderRadius.circular(34),
          boxShadow: [
            BoxShadow(
              color: Colors.black.withValues(alpha: isDark ? .5 : .12),
              blurRadius: 22,
              offset: const Offset(0, 6),
            ),
          ],
        ),
        child: ClipRRect(
          borderRadius: BorderRadius.circular(34),
          child: ColoredBox(
            color: isDark ? c.raised : c.card,
            child: Padding(
              padding: const EdgeInsets.symmetric(horizontal: 6),
              child: MediaQuery.removePadding(
                context: context,
                removeBottom: true,
                child: NavigationBarTheme(
                  data: NavigationBarTheme.of(context).copyWith(
                    backgroundColor: Colors.transparent,
                    height: 64,
                    indicatorColor: c.blue.withValues(alpha: isDark ? .24 : .11),
                    indicatorShape: const StadiumBorder(),
                  ),
                  child: child,
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class AppleColors {
  const AppleColors._(
    this.bg,
    this.card,
    this.raised,
    this.fill,
    this.line,
    this.text,
    this.sub,
    this.faint,
    this.blue,
    this.green,
    this.orange,
    this.red,
    this.segOn,
  );

  final Color bg, card, raised, fill, line, text, sub, faint, blue, green, orange, red, segOn;

  static const light = AppleColors._(
    Color(0xFFF2F2F7),
    Color(0xFFFFFFFF),
    Color(0xFFFFFFFF),
    Color(0xFFE6E6EB),
    Color(0xFFE0E0E5),
    Color(0xFF1C1C1E),
    Color(0xFF6C6C70),
    Color(0xFFAEAEB2),
    Color(0xFF007AFF),
    Color(0xFF34C759),
    Color(0xFFFF9500),
    Color(0xFFFF3B30),
    Color(0xFFFFFFFF),
  );
  static const dark = AppleColors._(
    Color(0xFF000000),
    Color(0xFF1C1C1E),
    Color(0xFF2C2C2E),
    Color(0xFF2C2C2E),
    Color(0xFF38383A),
    Color(0xFFFFFFFF),
    Color(0xFF98989F),
    Color(0xFF636366),
    Color(0xFF0A84FF),
    Color(0xFF30D158),
    Color(0xFFFF9F0A),
    Color(0xFFFF453A),
    Color(0xFF636366),
  );

  static AppleColors of(BuildContext context) => Theme.of(context).brightness == Brightness.dark ? dark : light;
}

ThemeData appleTheme(Brightness brightness) {
  final isDark = brightness == Brightness.dark;
  final c = isDark ? AppleColors.dark : AppleColors.light;
  final tint = Color.alphaBlend(c.blue.withValues(alpha: isDark ? .26 : .13), c.card);
  final onTint = isDark ? const Color(0xFFD6E9FF) : const Color(0xFF0055B3);
  final scheme = ColorScheme.fromSeed(seedColor: c.blue, brightness: brightness).copyWith(
    primary: c.blue,
    onPrimary: Colors.white,
    primaryContainer: tint,
    onPrimaryContainer: onTint,
    secondary: c.blue,
    onSecondary: Colors.white,
    secondaryContainer: tint,
    onSecondaryContainer: onTint,
    error: c.red,
    onError: Colors.white,
    surface: c.bg,
    onSurface: c.text,
    onSurfaceVariant: c.sub,
    surfaceContainerLowest: c.card,
    surfaceContainerLow: c.card,
    surfaceContainer: c.card,
    surfaceContainerHigh: c.raised,
    surfaceContainerHighest: c.fill,
    outline: c.faint,
    outlineVariant: c.line,
    surfaceTint: Colors.transparent,
  );
  const pill = StadiumBorder();
  RoundedRectangleBorder round(double r) => RoundedRectangleBorder(borderRadius: BorderRadius.circular(r));
  const bold = TextStyle(fontFamily: appleFont, fontWeight: FontWeight.w600, fontSize: 15);

  return ThemeData(
    useMaterial3: true,
    brightness: brightness,
    colorScheme: scheme,
    fontFamily: appleFont,
    scaffoldBackgroundColor: c.bg,
    splashFactory: NoSplash.splashFactory,
    appBarTheme: AppBarTheme(
      backgroundColor: c.bg,
      foregroundColor: c.text,
      elevation: 0,
      scrolledUnderElevation: 0,
      centerTitle: false,
      toolbarHeight: 64,
      titleTextStyle: appleLargeTitle.copyWith(color: c.text),
    ),
    cardTheme: CardThemeData(color: c.card, elevation: 0, shape: round(20)),
    dialogTheme: DialogThemeData(backgroundColor: c.raised, shape: round(22)),
    bottomSheetTheme: BottomSheetThemeData(
      backgroundColor: c.card,
      modalBackgroundColor: c.card,
      shape: const RoundedRectangleBorder(borderRadius: BorderRadius.vertical(top: Radius.circular(28))),
    ),
    navigationBarTheme: NavigationBarThemeData(
      backgroundColor: c.card,
      elevation: 0,
      height: 66,
      indicatorColor: Colors.transparent,
      overlayColor: const WidgetStatePropertyAll(Colors.transparent),
      iconTheme: WidgetStateProperty.resolveWith(
        (s) => IconThemeData(size: 25, color: s.contains(WidgetState.selected) ? c.blue : c.sub),
      ),
      labelTextStyle: WidgetStateProperty.resolveWith(
        (s) => TextStyle(
          fontFamily: appleFont,
          fontSize: 11,
          fontWeight: FontWeight.w600,
          color: s.contains(WidgetState.selected) ? c.blue : c.sub,
        ),
      ),
    ),
    floatingActionButtonTheme: FloatingActionButtonThemeData(
      backgroundColor: c.blue,
      foregroundColor: Colors.white,
      elevation: 3,
      highlightElevation: 3,
      shape: pill,
    ),
    filledButtonTheme: FilledButtonThemeData(
      style: FilledButton.styleFrom(shape: pill, textStyle: bold),
    ),
    outlinedButtonTheme: OutlinedButtonThemeData(
      style: OutlinedButton.styleFrom(
        shape: pill,
        side: BorderSide(color: c.line),
        textStyle: bold,
      ),
    ),
    textButtonTheme: TextButtonThemeData(
      style: TextButton.styleFrom(shape: pill, textStyle: bold),
    ),
    segmentedButtonTheme: SegmentedButtonThemeData(
      style: ButtonStyle(
        shape: WidgetStatePropertyAll(round(10)),
        side: WidgetStatePropertyAll(BorderSide(color: c.fill)),
        backgroundColor: WidgetStateProperty.resolveWith((s) => s.contains(WidgetState.selected) ? c.segOn : c.fill),
        foregroundColor: WidgetStatePropertyAll(c.text),
        textStyle: const WidgetStatePropertyAll(bold),
      ),
    ),
    chipTheme: ChipThemeData(
      shape: pill,
      side: BorderSide(color: c.line),
      backgroundColor: c.card,
      selectedColor: tint,
    ),
    switchTheme: SwitchThemeData(
      thumbColor: const WidgetStatePropertyAll(Colors.white),
      trackColor: WidgetStateProperty.resolveWith((s) => s.contains(WidgetState.selected) ? c.green : c.fill),
      trackOutlineColor: const WidgetStatePropertyAll(Colors.transparent),
    ),
    checkboxTheme: CheckboxThemeData(
      shape: const CircleBorder(),
      side: BorderSide(color: c.faint, width: 1.8),
    ),
    dividerTheme: DividerThemeData(color: c.line, thickness: .7),
    popupMenuTheme: PopupMenuThemeData(color: c.raised, shape: round(14)),
    snackBarTheme: SnackBarThemeData(behavior: SnackBarBehavior.floating, shape: round(16)),
  );
}
