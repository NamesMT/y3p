import 'package:material_ui/material_ui.dart';

import '../../rust/dart/keys.dart';
import '../../rust/problem.dart';
import '../../ui/look.dart';
import '../../ui/parts.dart';
import '../../ui/texts.dart';

/// Makes a password, and gives it only when the user takes it.
class GeneratorPage extends StatefulWidget {
  const GeneratorPage({super.key, required this.keep});

  /// Puts it into the draft of the form, before it is shown. Gives whether it is there.
  final Future<bool> Function(String password) keep;

  @override
  State<GeneratorPage> createState() => _GeneratorPageState();
}

class _GeneratorPageState extends State<GeneratorPage> {
  bool _isWords = false;
  double _length = 20;
  double _words = 5;

  /// Small letters, capital letters, digits and symbols
  final _kinds = [true, true, true, true];

  String? _password;
  Object? _problem;

  /// Only what was asked for last is shown.
  int _turn = 0;

  @override
  void initState() {
    super.initState();
    _make();
  }

  Future<void> _make() async {
    final turn = ++_turn;
    final [lower, upper, digits, symbols] = _kinds;
    try {
      final password = _isWords
          ? await randomWords(count: _words.round())
          : await randomPassword(
              length: _length.round(),
              kinds: PasswordKinds(lower: lower, upper: upper, digits: digits, symbols: symbols),
            );
      if (!mounted || turn != _turn) return;
      if (!await widget.keep(password)) throw Problem.unavailable;
      if (!mounted || turn != _turn) return;
      setState(() {
        _password = password;
        _problem = null;
      });
    } catch (problem) {
      if (mounted && turn == _turn) setState(() => _problem = problem);
    }
  }

  void _change(VoidCallback change) {
    setState(change);
    _make();
  }

  @override
  Widget build(BuildContext context) {
    final colours = Theme.of(context).colorScheme;
    final password = _password;
    final number = (_isWords ? _words : _length).round();
    final (least, most) = _isWords ? (4, 10) : (8, 64);
    final length = _isWords
        ? t('generator.wordsLength', {'number': number})
        : t('generator.charactersLength', {'number': number});
    return FormPage(
      title: t('generator.title'),
      onBack: () => Navigator.of(context).pop(),
      bottom: Row(
        spacing: 8,
        children: [
          Expanded(
            child: FilledButton(
              onPressed: password == null ? null : () => Navigator.of(context).pop(password),
              child: Text(t('generator.use'), textAlign: TextAlign.center),
            ),
          ),
          Expanded(
            child: OutlinedButton(
              onPressed: _make,
              child: Text(t('generator.another'), textAlign: TextAlign.center),
            ),
          ),
        ],
      ),
      children: [
        Semantics(
          liveRegion: true,
          child: Container(
            // So that nothing jumps with the next one.
            constraints: const BoxConstraints(minHeight: 96),
            padding: const EdgeInsets.all(16),
            decoration: BoxDecoration(
              color: colours.surface,
              borderRadius: BorderRadius.circular(Shapes.of(context).corner),
            ),
            child: Text(password ?? '', style: const TextStyle(fontSize: 18, fontWeight: FontWeight.w600)),
          ),
        ),
        if (_problem case final problem?) ProblemText(problem),
        RadioGroup<bool>(
          groupValue: _isWords,
          onChanged: (isWords) => _change(() => _isWords = isWords ?? _isWords),
          child: Semantics(
            label: t('generator.madeOf'),
            explicitChildNodes: true,
            child: Column(
              children: [
                RadioListTile(contentPadding: EdgeInsets.zero, value: false, title: Text(t('generator.characters'))),
                RadioListTile(
                  contentPadding: EdgeInsets.zero,
                  value: true,
                  title: Text(t('generator.words')),
                  subtitle: Text(t('generator.wordsHint')),
                ),
              ],
            ),
          ),
        ),
        Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            ExcludeSemantics(child: Text(length)),
            Slider(
              value: number.toDouble(),
              min: least.toDouble(),
              max: most.toDouble(),
              divisions: most - least,
              semanticFormatterCallback: (_) => length,
              onChanged: (value) => setState(() => _isWords ? _words = value : _length = value),
              onChangeEnd: (_) => _make(),
            ),
          ],
        ),
        if (!_isWords)
          Column(
            children: [
              for (final (index, label) in [
                t('generator.lower'),
                t('generator.upper'),
                t('generator.digits'),
                t('generator.symbols', {'symbols': passwordSymbols()}),
              ].indexed)
                CheckboxListTile(
                  contentPadding: EdgeInsets.zero,
                  value: _kinds[index],
                  // One has to stay.
                  onChanged: _kinds[index] && _kinds.where((isOn) => isOn).length == 1
                      ? null
                      : (isOn) => _change(() => _kinds[index] = isOn ?? false),
                  title: Text(label),
                ),
            ],
          ),
      ],
    );
  }
}
