import 'package:material_ui/material_ui.dart';

import '../../ui/symbols.dart';
import '../../ui/texts.dart';
import '../../ui/tile.dart';

/// A symbol, a letter or an emoji, on a colour. Nothing is the first letter of the name, and grey.
class IconPicker extends StatefulWidget {
  const IconPicker({
    super.key,
    required this.name,
    required this.icon,
    required this.hue,
    required this.onIcon,
    required this.onHue,
  });

  final String name;
  final String? icon;
  final int? hue;
  final ValueChanged<String?> onIcon;
  final ValueChanged<int?> onHue;

  @override
  State<IconPicker> createState() => _IconPickerState();
}

class _IconPickerState extends State<IconPicker> {
  late final _text = TextEditingController(text: _isSymbol ? '' : widget.icon);
  late bool _isFree = widget.hue != null && !hues.any((colour) => colour.hue == widget.hue);

  bool get _isSymbol => symbols.containsKey(widget.icon);

  @override
  void dispose() {
    _text.dispose();
    super.dispose();
  }

  void _typed(String text) {
    final icon = iconText(text);
    // Not while a keyboard is still putting a character together.
    if (!_text.value.composing.isValid && text.trim() != (icon ?? '')) _text.text = icon ?? '';
    widget.onIcon(icon);
  }

  Widget _choice({required String name, required bool isChosen, required VoidCallback onTap, required Widget child}) =>
      Semantics(
        inMutuallyExclusiveGroup: true,
        checked: isChosen,
        child: IconButton(
          onPressed: onTap,
          tooltip: name,
          constraints: const BoxConstraints(minWidth: 48, minHeight: 48),
          style: IconButton.styleFrom(
            shape: RoundedRectangleBorder(
              borderRadius: BorderRadius.circular(12),
              side: isChosen ? BorderSide(color: Theme.of(context).colorScheme.onSurface, width: 2) : BorderSide.none,
            ),
          ),
          icon: child,
        ),
      );

  Widget _dot({Color? colour, Gradient? gradient}) => SizedBox.square(
    dimension: 26,
    child: DecoratedBox(
      decoration: BoxDecoration(color: colour, gradient: gradient, shape: BoxShape.circle),
    ),
  );

  @override
  Widget build(BuildContext context) {
    final hue = widget.hue;
    final colour = Theme.of(context).colorScheme.onSurface;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: 8,
      children: [
        Align(
          alignment: AlignmentDirectional.centerStart,
          child: EntryTile(name: widget.name, icon: widget.icon, hue: hue, size: 60),
        ),
        Semantics(
          label: t('field.icon'),
          explicitChildNodes: true,
          child: Wrap(
            children: [
              _choice(
                name: t('form.letter'),
                isChosen: !_isSymbol,
                onTap: () => widget.onIcon(iconText(_text.text)),
                child: Text(
                  'Aa',
                  textScaler: TextScaler.noScaling,
                  style: TextStyle(color: colour, fontSize: 18),
                ),
              ),
              for (final MapEntry(key: symbol, value: (label, _)) in symbols.entries)
                _choice(
                  name: t(label),
                  isChosen: widget.icon == symbol,
                  onTap: () => widget.onIcon(symbol),
                  child: SymbolPicture(symbol, size: 24, colour: colour),
                ),
            ],
          ),
        ),
        if (!_isSymbol)
          TextField(
            controller: _text,
            autocorrect: false,
            decoration: InputDecoration(
              labelText: t('form.letter'),
              hintText: widget.name.trim().characters.firstOrNull?.toUpperCase(),
            ),
            onChanged: _typed,
          ),
        Semantics(
          label: t('field.colour'),
          explicitChildNodes: true,
          child: Wrap(
            children: [
              for (final one in [for (final colour in hues) colour.hue, null])
                _choice(
                  name: hueName(one),
                  isChosen: !_isFree && hue == one,
                  onTap: () {
                    setState(() => _isFree = false);
                    widget.onHue(one);
                  },
                  child: _dot(colour: tileColours(one).$1),
                ),
              _choice(
                name: t('form.anotherColour'),
                isChosen: _isFree,
                onTap: () {
                  setState(() => _isFree = true);
                  if (hue == null) widget.onHue(hues.first.hue);
                },
                child: _dot(
                  gradient: SweepGradient(colors: [for (var hue = 0; hue <= 360; hue += 30) tileColours(hue % 360).$1]),
                ),
              ),
            ],
          ),
        ),
        if (_isFree)
          Semantics(
            label: t('field.colour'),
            child: Slider(
              value: (hue ?? 0).toDouble(),
              max: 359,
              divisions: 359,
              activeColor: tileColours(hue).$1,
              semanticFormatterCallback: (value) => hueName(value.round()),
              onChanged: (value) => widget.onHue(value.round()),
            ),
          ),
      ],
    );
  }
}
