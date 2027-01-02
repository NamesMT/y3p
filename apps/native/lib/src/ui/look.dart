import 'package:flutter/services.dart' show SystemUiOverlayStyle;
import 'package:material_ui/material_ui.dart';

/// The colours of a look, for light and for dark, as in `locals/ui/src/theme/theme.ts`, in the order of [_design].
const _colours = {
  'calm': (
    [0xfbf1ea, 0xffffff, 0x3a231a, 0x755648, 0xecd6c9, 0xe9a27e, 0x3a1d10, 0xb3261e],
    [0x17233a, 0x22324f, 0xe8effa, 0xa8b7d1, 0x3a4c6e, 0xf2b62b, 0x17233a, 0xf2b62b],
  ),
  'compact': (
    [0xffffff, 0xf0f0f6, 0x16161d, 0x565666, 0xcfcfdb, 0xb3123f, 0xffffff, 0xa14a00],
    [0x1c1c24, 0x292934, 0xececf2, 0xababbb, 0x444454, 0xff7a9c, 0x1c1c24, 0xffb35c],
  ),
  'large': (
    [0xe2f3ec, 0xcbe6db, 0x08302f, 0x2b5a54, 0x94c3b3, 0xa3264b, 0xffffff, 0x8a3a00],
    [0x0c3b3a, 0x15504d, 0xf0fbf6, 0xb3d9cf, 0x34726c, 0xffb3c1, 0x0c3b3a, 0xffc46b],
  ),
};

/// What a look changes beside the colours.
class Shapes extends ThemeExtension<Shapes> {
  const Shapes({required this.corner, required this.row, required this.code, required this.tile});

  final double corner;

  /// Above and below what is in a row
  final double row;

  /// The size of the digits of a code
  final double code;

  /// The side of the icon of an entry
  final double tile;

  static Shapes of(BuildContext context) => Theme.of(context).extension<Shapes>()!;

  @override
  Shapes copyWith() => this;

  @override
  Shapes lerp(Shapes? other, double t) => t < 0.5 ? this : other ?? this;
}

const _shapes = {
  'calm': Shapes(corner: 14, row: 12, code: 26, tile: 34),
  'compact': Shapes(corner: 8, row: 6, code: 22, tile: 28),
  'large': Shapes(corner: 18, row: 16, code: 34, tile: 44),
};

/// `look`: `calm`, `compact` or `large`.
ThemeData look(String look, Brightness brightness) {
  final (light, dark) = _colours[look]!;
  final shapes = _shapes[look]!;
  final [background, surface, text, quiet, line, accent, onAccent, warning] = [
    for (final colour in brightness == Brightness.light ? light : dark) Color(0xff000000 | colour),
  ];
  final shape = RoundedRectangleBorder(borderRadius: BorderRadius.circular(shapes.corner));
  final fields = InputDecorationThemeData(
    filled: true,
    fillColor: surface,
    floatingLabelStyle: TextStyle(color: quiet),
    helperMaxLines: 6,
    errorMaxLines: 6,
    border: OutlineInputBorder(borderRadius: BorderRadius.circular(shapes.corner)),
  );
  return ThemeData(
    brightness: brightness,
    extensions: [shapes],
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
      secondaryContainer: accent,
      onSecondaryContainer: onAccent,
    ),
    iconTheme: IconThemeData(color: quiet),
    dividerTheme: DividerThemeData(color: line),
    appBarTheme: AppBarThemeData(
      backgroundColor: background,
      scrolledUnderElevation: 0,
      systemOverlayStyle: bars(brightness),
    ),
    navigationBarTheme: NavigationBarThemeData(
      backgroundColor: surface,
      indicatorColor: accent,
      iconTheme: WidgetStateProperty.resolveWith(
        (states) => IconThemeData(color: states.contains(WidgetState.selected) ? onAccent : quiet),
      ),
    ),
    textButtonTheme: TextButtonThemeData(style: TextButton.styleFrom(foregroundColor: text)),
    filledButtonTheme: FilledButtonThemeData(
      style: FilledButton.styleFrom(minimumSize: const Size(64, 52), shape: shape),
    ),
    outlinedButtonTheme: OutlinedButtonThemeData(
      style: OutlinedButton.styleFrom(minimumSize: const Size(64, 52), foregroundColor: text, shape: shape),
    ),
    inputDecorationTheme: fields,
    dropdownMenuTheme: DropdownMenuThemeData(
      inputDecorationTheme: fields,
      menuStyle: MenuStyle(shape: WidgetStatePropertyAll(shape)),
    ),
    popupMenuTheme: PopupMenuThemeData(shape: shape),
    dialogTheme: DialogThemeData(shape: shape),
  );
}

/// The bars of Android: see-through, with icons that can be seen on our background.
SystemUiOverlayStyle bars(Brightness brightness) {
  final icons = brightness == Brightness.light ? Brightness.dark : Brightness.light;
  const clear = Color(0x00000000);
  return SystemUiOverlayStyle(
    statusBarColor: clear,
    statusBarIconBrightness: icons,
    systemNavigationBarColor: clear,
    systemNavigationBarIconBrightness: icons,
  );
}
