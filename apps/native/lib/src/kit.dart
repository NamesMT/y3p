import 'dart:math';

import 'package:material_ui/material_ui.dart';

import 'parts.dart';
import 'rust/dart.dart';

enum _Step { choose, show, check }

/// Makes a recovery kit, shows it once, and asks for one group of it, so that nobody goes on with a kit that
/// they can't read.
class KitSteps extends StatefulWidget {
  const KitSteps({super.key, required this.vault, this.password, required this.onDone});

  final String vault;

  /// Of a vault that was just made. Otherwise the user types it here.
  final String? password;

  /// Also if the user skipped it.
  final VoidCallback onDone;

  @override
  State<KitSteps> createState() => _KitStepsState();
}

class _KitStepsState extends State<KitSteps> {
  final _password = TextEditingController();
  final _typed = TextEditingController();
  _Step _step = _Step.choose;
  bool _isStrict = false;
  bool _isBusy = false;
  Object? _problem;
  NewKit? _kit;

  /// The group that is asked for, from 0
  int _asked = 0;
  String? _error;

  bool get _isFirst => widget.password != null;
  List<String> get _groups => _kit!.code.split('-');

  Future<void> _try(Future<void> Function() work) async {
    if (_isBusy) return;
    setState(() {
      _isBusy = true;
      _problem = null;
    });
    try {
      await work();
    } catch (problem) {
      if (mounted) setState(() => _problem = problem);
    }
    if (mounted) setState(() => _isBusy = false);
  }

  Future<void> _make() => _try(() async {
    final password = widget.password ?? _password.text;
    final kit = await makeKit(vault: widget.vault, password: password, isStrict: _isStrict);
    if (!mounted) return;
    _password.clear();
    setState(() {
      _kit = kit;
      _step = _Step.show;
    });
  });

  void _ask() => setState(() {
    _asked = Random().nextInt(_groups.length);
    _typed.clear();
    _error = null;
    _step = _Step.check;
  });

  Future<void> _check() async {
    final typed = _typed.text
        .replaceAll(RegExp(r'[\s-]'), '')
        .toUpperCase()
        .replaceAll('O', '0')
        .replaceAll(RegExp('[IL]'), '1');
    if (typed != _groups[_asked]) {
      final other = _groups.indexOf(typed) + 1;
      setState(() {
        _error = switch (typed.length) {
          != 5 => 'A group has 5 characters.',
          _ when other > 0 => 'That is group $other. Type group ${_asked + 1}.',
          _ => 'That is not group ${_asked + 1} of kit ${_kit!.id}. If your copy is wrong, show the kit again.',
        };
      });
      return;
    }
    await _try(() async {
      await confirmKit(vault: widget.vault, kit: _kit!.id);
      if (mounted) widget.onDone();
    });
  }

  Future<void> _skip() async {
    final isSure = await ask(
      context,
      title: 'Skip saving your kit?',
      text: switch (_kit) {
        null when !_isFirst => 'Nothing has changed.',
        NewKit(:final id) when !_isFirst =>
          'Kit $id replaced your old kit. Without it, a new backup opens only on this device.',
        _ =>
          'If you forget your master password or lose this device, nobody can open this vault again. A backup '
              'doesn’t help: without a kit, it opens only on this device.',
      },
      yes: 'Skip without saving',
      no: 'Go back to my kit',
    );
    if (isSure && mounted) widget.onDone();
  }

  void _leave() => _isFirst || _kit != null ? _skip() : widget.onDone();

  @override
  void dispose() {
    _password.dispose();
    _typed.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final problem = _problem;
    final skip = TextButton(onPressed: _isBusy ? null : _leave, child: Text(_isFirst ? 'Skip for now' : 'Cancel'));
    final kit = _kit;
    return switch (_step) {
      _Step.choose => FormPage(
        title: 'Choose a recovery kit',
        step: _isFirst ? 'Step 2 of 3' : null,
        onBack: _isBusy ? null : _leave,
        children: [
          const Text(
            'A recovery kit is a code that you write down. Without one, a backup can’t be opened on any other '
            'device, not even with your master password.',
          ),
          RadioGroup<bool>(
            groupValue: _isStrict,
            onChanged: (isStrict) => setState(() => _isStrict = isStrict!),
            child: const Column(
              children: [
                RadioListTile(
                  value: false,
                  title: Text('Normal · recommended'),
                  subtitle: Text(
                    'The code opens a backup without your password. It helps if you forget the password. Keep it '
                    'private and separate from the backup.',
                  ),
                ),
                RadioListTile(
                  value: true,
                  title: Text('Strict'),
                  subtitle: Text(
                    'You also need your master password. Use a long one. If you forget it, this kit can’t help.',
                  ),
                ),
              ],
            ),
          ),
          if (!_isFirst) PasswordField(controller: _password, onSubmitted: _make),
          if (problem != null) ProblemText(problem),
          FilledButton(onPressed: _isBusy ? null : _make, child: Text(_isBusy ? 'Making it…' : 'Show my kit')),
          skip,
        ],
      ),
      _Step.show => FormPage(
        title: 'Recovery kit ${kit!.id}',
        step: _isFirst ? 'Step 3 of 3' : null,
        onBack: _leave,
        children: [
          Text(
            kit.isStrict
                ? 'This code opens a backup only together with the master password from the time of that backup.'
                : 'Anyone with this code and a backup can open the vault without your password. Keep them in '
                      'separate places.',
          ),
          Semantics(
            label: 'Kit code: ${kit.code.split('').join(' ')}',
            excludeSemantics: true,
            child: Wrap(
              spacing: 16,
              runSpacing: 8,
              children: [for (final group in _groups) Text(group, style: _codeStyle)],
            ),
          ),
          Center(
            child: Semantics(
              image: true,
              label: 'The kit code as a QR code',
              child: CustomPaint(size: const Size.square(200), painter: _Squares(kit)),
            ),
          ),
          const Text(
            'Write the code down, with the number of the kit. Don’t keep it only on this device: you need it when '
            'the device is gone.',
          ),
          const Warning(
            title: 'This kit needs a backup',
            text: 'It contains no entries. Export an encrypted backup too, and keep it elsewhere.',
          ),
          FilledButton(onPressed: _ask, child: const Text('I saved it')),
          TextButton(onPressed: _skip, child: const Text('Skip for now')),
        ],
      ),
      _Step.check => FormPage(
        title: 'Check your saved kit',
        onBack: () => setState(() => _step = _Step.show),
        children: [
          Text('Find kit ${kit!.id}, and type its group ${_asked + 1}. Count from left to right.'),
          TextField(
            controller: _typed,
            autofocus: true,
            autocorrect: false,
            enableSuggestions: false,
            enableIMEPersonalizedLearning: false,
            textCapitalization: TextCapitalization.characters,
            decoration: InputDecoration(
              labelText: 'Group ${_asked + 1} of ${_groups.length}',
              errorText: _error,
              errorMaxLines: 4,
            ),
            onChanged: (_) => setState(() => _error = null),
            onSubmitted: (_) => _check(),
          ),
          if (problem != null) ProblemText(problem),
          FilledButton(onPressed: _isBusy ? null : _check, child: const Text('Confirm')),
          TextButton(
            onPressed: _isBusy ? null : () => setState(() => _step = _Step.show),
            child: const Text('Show kit again'),
          ),
        ],
      ),
    };
  }
}

const _codeStyle = TextStyle(
  fontSize: 24,
  fontWeight: FontWeight.w600,
  letterSpacing: 2,
  fontFeatures: [FontFeature.tabularFigures()],
);

/// Dark on light in both looks, with the border that readers need.
class _Squares extends CustomPainter {
  const _Squares(this.kit);

  static const _border = 4;
  final NewKit kit;

  @override
  void paint(Canvas canvas, Size size) {
    final side = size.width / (kit.size + 2 * _border);
    final paint = Paint()..isAntiAlias = false;
    canvas.drawRect(Offset.zero & size, paint..color = const Color(0xffffffff));
    paint.color = const Color(0xff000000);
    for (final (index, dark) in kit.squares.indexed) {
      if (dark == 0) continue;
      final (row, column) = (index ~/ kit.size + _border, index % kit.size + _border);
      canvas.drawRect(Rect.fromLTRB(column * side, row * side, (column + 1) * side, (row + 1) * side), paint);
    }
  }

  @override
  bool shouldRepaint(_Squares old) => old.kit != kit;
}
