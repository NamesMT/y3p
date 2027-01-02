import 'package:material_ui/material_ui.dart';

/// The colours of the theme Calm, as in `locals/ui/src/theme/theme.ts`.
ThemeData look(Brightness brightness) {
  final isLight = brightness == Brightness.light;
  Color pick(int light, int dark) => Color(0xff000000 | (isLight ? light : dark));
  final background = pick(0xfbf1ea, 0x17233a);
  final surface = pick(0xffffff, 0x22324f);
  final text = pick(0x3a231a, 0xe8effa);
  final quiet = pick(0x755648, 0xa8b7d1);
  final line = pick(0xecd6c9, 0x3a4c6e);
  final accent = pick(0xe9a27e, 0xf2b62b);
  final onAccent = pick(0x3a1d10, 0x17233a);
  final warning = pick(0xb3261e, 0xf2b62b);
  final shape = RoundedRectangleBorder(borderRadius: BorderRadius.circular(14));
  return ThemeData(
    brightness: brightness,
    scaffoldBackgroundColor: background,
    colorScheme: ColorScheme(
      brightness: brightness,
      primary: accent,
      onPrimary: onAccent,
      secondary: accent,
      onSecondary: onAccent,
      error: warning,
      onError: surface,
      surface: surface,
      onSurface: text,
      onSurfaceVariant: quiet,
      outline: quiet,
      outlineVariant: line,
    ),
    filledButtonTheme: FilledButtonThemeData(
      style: FilledButton.styleFrom(minimumSize: const Size.fromHeight(52), shape: shape),
    ),
    outlinedButtonTheme: OutlinedButtonThemeData(
      style: OutlinedButton.styleFrom(minimumSize: const Size.fromHeight(52), foregroundColor: text, shape: shape),
    ),
    inputDecorationTheme: InputDecorationThemeData(
      filled: true,
      fillColor: surface,
      border: OutlineInputBorder(borderRadius: BorderRadius.circular(14)),
    ),
  );
}
