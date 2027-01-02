import 'dart:convert';
import 'dart:math';

import 'package:flutter/foundation.dart' show LicenseEntryWithLineBreaks, LicenseRegistry;
import 'package:material_ui/material_ui.dart';

import 'look.dart';
import 'symbols.dart';
import 'texts.dart';

/// The icon of an entry: a symbol, a letter or an emoji, on a colour. As in `locals/ui/src/entry`.
class EntryTile extends StatelessWidget {
  const EntryTile({super.key, required this.name, required this.icon, required this.hue, this.size});

  final String name;
  final String? icon;
  final int? hue;

  /// Or that of the look
  final double? size;

  @override
  Widget build(BuildContext context) {
    final shapes = Shapes.of(context);
    final size = this.size ?? shapes.tile;
    final (background, colour) = tileColours(hue);
    final symbol = symbols[icon];
    return ExcludeSemantics(
      child: Container(
        width: size,
        height: size,
        alignment: Alignment.center,
        decoration: BoxDecoration(color: background, borderRadius: BorderRadius.circular(size * 0.3)),
        child: symbol == null
            ? Text(
                _letter,
                // It grows with the tile, and not with the text.
                textScaler: TextScaler.noScaling,
                style: TextStyle(color: colour, fontSize: size * 0.5, fontWeight: FontWeight.w700, height: 1),
              )
            : SymbolPicture(icon!, size: size * 0.62, colour: colour),
      ),
    );
  }

  /// A longer text is a symbol that only a later version knows.
  String get _letter => switch (icon?.characters) {
    final own? when own.length <= 2 => icon!,
    _ => switch (name.trim().characters.firstOrNull) {
      final first? => first.toUpperCase(),
      null => '?',
    },
  };
}

class SymbolPicture extends StatelessWidget {
  const SymbolPicture(this.symbol, {super.key, required this.size, required this.colour});

  final String symbol;
  final double size;
  final Color colour;

  @override
  Widget build(BuildContext context) => CustomPaint(size: Size.square(size), painter: _Symbol(symbol, colour));
}

class _Symbol extends CustomPainter {
  const _Symbol(this.symbol, this.colour);

  final String symbol;
  final Color colour;

  static final _paths = <String, Path>{};

  @override
  void paint(Canvas canvas, Size size) {
    canvas
      ..scale(size.width / 24)
      ..drawPath(
        _paths[symbol] ??= _read(symbols[symbol]!.$2),
        Paint()
          ..color = colour
          ..style = PaintingStyle.stroke
          ..strokeWidth = 2
          ..strokeCap = StrokeCap.round
          ..strokeJoin = StrokeJoin.round,
      );
  }

  static Path _read(String lines) {
    final path = Path();
    for (final line in lines.split('\n')) {
      final [command, ...rest] = line.split(' ');
      switch ((command, [for (final number in rest) double.parse(number)])) {
        case ('M', [final x, final y]):
          path.moveTo(x, y);
        case ('L', [final x, final y]):
          path.lineTo(x, y);
        case ('Q', [final x1, final y1, final x, final y]):
          path.quadraticBezierTo(x1, y1, x, y);
        case ('C', [final x1, final y1, final x2, final y2, final x, final y]):
          path.cubicTo(x1, y1, x2, y2, x, y);
        case ('A', [final radius, final isLarge, final isClockwise, final x, final y]):
          path.arcToPoint(
            Offset(x, y),
            radius: Radius.circular(radius),
            largeArc: isLarge == 1,
            clockwise: isClockwise == 1,
          );
        case ('Z', _):
          path.close();
      }
    }
    return path;
  }

  @override
  bool shouldRepaint(_Symbol old) => old.symbol != symbol || old.colour != colour;
}

/// For the page with the licences.
void addLicences() =>
    LicenseRegistry.addLicense(() => Stream.value(const LicenseEntryWithLineBreaks(['Lucide'], symbolsLicence)));

/// What the user calls it. A letter is its own name, and so is a symbol of a later version.
String iconName(String icon) => switch (symbols[icon]) {
  (final label, _) => t(label),
  null => icon,
};

/// The first one or two characters of a text, as a reader counts them. The format takes at most 64 bytes.
String? iconText(String text) {
  var icon = '';
  for (final character in text.trim().characters.take(2)) {
    if (utf8.encode(icon + character).length > 64) break;
    icon += character;
  }
  return icon.isEmpty ? null : icon;
}

/// The seven colours to choose from: their hue, lightness and chroma. An entry stores only the hue, or none for grey.
const hues = [
  (name: 'blue', hue: 261, lightness: 0.563, chroma: 0.182),
  (name: 'teal', hue: 185, lightness: 0.537, chroma: 0.0925),
  (name: 'green', hue: 145, lightness: 0.5355, chroma: 0.128),
  (name: 'yellow', hue: 87, lightness: 0.822, chroma: 0.157),
  (name: 'orange', hue: 42, lightness: 0.569, chroma: 0.163),
  (name: 'red', hue: 15, lightness: 0.5555, chroma: 0.189),
  (name: 'purple', hue: 306, lightness: 0.5375, chroma: 0.192),
];

/// By hue, and the last and the first one again around the ends
final _circle = () {
  final sorted = [...hues]..sort((one, other) => one.hue - other.hue);
  moved(int place, int by) {
    final (:name, :hue, :lightness, :chroma) = sorted[place];
    return (name: name, hue: hue + by, lightness: lightness, chroma: chroma);
  }

  return [moved(sorted.length - 1, -360), ...sorted, moved(0, 360)];
}();

final _tiles = <int, (Color, Color)>{};
const _white = Color(0xffffffff);

/// The background and what stands on it. A hue between two of the seven gets a colour between them.
(Color, Color) tileColours(int? hue) {
  if (hue == null) return (const Color(0xff5b6472), _white);
  return _tiles[hue] ??= () {
    final next = _circle.indexWhere((colour) => colour.hue > hue);
    final (from, to) = (_circle[next - 1], _circle[next]);
    final part = (hue - from.hue) / (to.hue - from.hue);
    double between(double one, double other) => one + (other - one) * part;
    final background = _oklch(between(from.lightness, to.lightness), between(from.chroma, to.chroma), hue);
    // One of the two always has at least 4.5:1.
    final isDark = 1.05 / (background.computeLuminance() + 0.05) >= 4.5;
    return (background, isDark ? _white : const Color(0xff000000));
  }();
}

/// What the user calls it. Between two of the seven, the name of the nearer one.
String hueName(int? hue) {
  if (hue == null) return t('symbols.grey');
  int far(({String name, int hue, double lightness, double chroma}) colour) => (colour.hue - hue).abs();
  final nearest = _circle.reduce((one, other) => far(other) < far(one) ? other : one);
  if (far(nearest) > 0) return t('symbols.close', {'colour': nearest.name});
  return switch (nearest.name) {
    'blue' => t('symbols.blue'),
    'teal' => t('symbols.teal'),
    'green' => t('symbols.green'),
    'yellow' => t('symbols.yellow'),
    'orange' => t('symbols.orange'),
    'red' => t('symbols.red'),
    _ => t('symbols.purple'),
  };
}

/// With the strongest chroma that a screen can show: see `hex` in `locals/ui/src/theme/tinted.ts`.
Color _oklch(double lightness, double chroma, int hue) {
  bool canShow(List<double> rgb) => rgb.every((part) => part > -0.0001 && part < 1.0001);
  var rgb = _linear(lightness, chroma, hue);
  if (!canShow(rgb)) {
    var (low, high) = (0.0, chroma);
    while (high - low > 0.0001) {
      final middle = (low + high) / 2;
      canShow(_linear(lightness, middle, hue)) ? low = middle : high = middle;
    }
    rgb = _linear(lightness, low, hue);
  }
  final [red, green, blue] = [
    for (final part in rgb) (part <= 0.0031308 ? part * 12.92 : 1.055 * pow(part, 1 / 2.4) - 0.055).clamp(0.0, 1.0),
  ];
  return Color.from(alpha: 1, red: red, green: green, blue: blue);
}

/// With the numbers of https://bottosson.github.io/posts/oklab/
List<double> _linear(double lightness, double chroma, int hue) {
  final a = chroma * cos(hue / 180 * pi);
  final b = chroma * sin(hue / 180 * pi);
  final l = pow(lightness + 0.3963377774 * a + 0.2158037573 * b, 3);
  final m = pow(lightness - 0.1055613458 * a - 0.0638541728 * b, 3);
  final s = pow(lightness - 0.0894841775 * a - 1.291485548 * b, 3);
  return [
    4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
    -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
    -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s,
  ];
}
