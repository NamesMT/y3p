import 'dart:math';

import 'package:material_ui/material_ui.dart';

import '../../app/shell.dart';
import '../../platform/files.dart';
import '../../rust/dart.dart';
import '../../rust/dart/keys.dart';
import '../../rust/problem.dart';
import '../../ui/parts.dart';
import '../../ui/texts.dart';
import '../vault/unlock.dart';
import 'fresh.dart';

enum _Step { why, advice, choose, ask, show, check, skip, done }

/// Makes a recovery kit, shows it once, and asks for one group of it, so that nobody goes on with a kit that
/// they can't read.
class KitSteps extends StatefulWidget {
  const KitSteps({super.key, required this.vault, this.password, this.old, required this.onDone});

  final String vault;

  /// Of a vault that was just made. Otherwise the user types it here.
  final String? password;

  /// With the kit that is replaced, if there is one
  final Safety? old;

  /// Also if the user skipped it.
  final VoidCallback onDone;

  @override
  State<KitSteps> createState() => _KitStepsState();
}

class _KitStepsState extends State<KitSteps> with Try {
  final _password = TextEditingController();
  final _typed = TextEditingController();
  late _Step _step = _hasOld ? _Step.why : _Step.choose;
  late bool _isStrict = _wasStrict;

  /// Somebody may have the old one.
  bool? _isKnown;
  NewKit? _kit;

  /// The group that is asked for, from 0
  int _asked = 0;
  String? _error;

  bool get _isFirst => widget.password != null;
  bool get _hasOld => widget.old?.oldKit != null || widget.old?.hasKit == true;
  bool get _wasStrict => widget.old?.oldKit?.isStrict ?? widget.old?.isStrict ?? false;
  List<String> get _groups => _kit!.code.split('-');

  void _go(_Step step) => setState(() {
    _step = step;
    problem = null;
  });

  Future<void> _make() => attempt(() async {
    final password = widget.password ?? _password.text;
    final kit = await makeKit(vault: widget.vault, password: password, isStrict: _isStrict);
    if (!mounted) return;
    _password.clear();
    _kit = kit;
    _go(_Step.show);
  });

  void _ask() {
    _asked = Random().nextInt(_groups.length);
    _typed.clear();
    _error = null;
    _go(_Step.check);
  }

  Future<void> _check() async {
    final typed = symbolsOf(_typed.text);
    if (typed != _groups[_asked]) {
      final other = _groups.indexOf(typed) + 1;
      setState(() {
        _error = switch (typed.length) {
          != 5 => t('kit.groupLength'),
          _ when other > 0 => t('kit.otherGroup', {'other': other, 'number': _asked + 1}),
          _ => t('kit.wrongGroup', {'number': _asked + 1, 'id': _kit!.id}),
        };
      });
      return;
    }
    await attempt(() async {
      await confirmKit(vault: widget.vault, kit: _kit!.id);
      if (!mounted) return;
      _hasOld ? _go(_Step.done) : widget.onDone();
    });
  }

  /// Nothing was made yet, so nothing has changed.
  void _leave() => _kit == null && !_isFirst ? widget.onDone() : _go(_Step.skip);

  Future<void> _print(String vault) => attempt(() async {
    final kit = _kit!;
    final kind = kit.isStrict ? 'strict' : 'normal';
    final date = dateText(DateTime.now().millisecondsSinceEpoch, withYear: true);
    await printKit(
      title: t('kit.printedTitle', {'id': kit.id}),
      code: kit.code,
      squares: kit.squares,
      size: kit.size,
      texts: [
        t('kit.printedKind', {'kind': kind, 'vault': vault, 'date': date}),
        kit.isStrict ? t('kit.printedStrict') : t('kit.printedNormal'),
        t('kit.printedNoEntries'),
        t('kit.printedUse'),
        t('kit.printedScan'),
      ],
    );
  });

  @override
  void dispose() {
    _password.dispose();
    _typed.dispose();
    super.dispose();
  }

  Widget _kinds() => RadioGroup<bool>(
    groupValue: _isStrict,
    onChanged: (isStrict) => setState(() => _isStrict = isStrict!),
    child: Column(
      children: [
        RadioListTile(value: false, title: Text(t('kit.normal')), subtitle: Text(t('kit.normalHint'))),
        RadioListTile(value: true, title: Text(t('kit.strict')), subtitle: Text(t('kit.strictHint'))),
      ],
    ),
  );

  @override
  Widget build(BuildContext context) {
    final current = Shell.of(context).vault(widget.vault);
    if (current == null) return const Scaffold();
    final vault = isolated(nameOf(current));
    final kit = _kit;
    final problem = this.problem;
    final failed = problem == null || problem == Problem.wrongCredential
        ? null
        : ProblemText(problem, title: t('keys.kitNotMade'));
    final old = {'id': widget.old?.oldKit?.id ?? widget.old?.kit ?? '', 'vault': vault};
    return switch (_step) {
      _Step.why => FormPage(
        title: t('keys.newKit'),
        step: vault,
        onBack: widget.onDone,
        children: [
          Text(_wasStrict ? t('keys.newKitStrict', {...old}) : t('keys.newKitNormal', {...old})),
          Section(t('keys.whyKit')),
          RadioGroup<bool>(
            groupValue: _isKnown,
            onChanged: (isKnown) => setState(() => _isKnown = isKnown),
            child: Column(
              children: [
                RadioListTile(value: false, title: Text(t('keys.another')), subtitle: Text(t('keys.anotherKitHint'))),
                RadioListTile(value: true, title: Text(t('keys.kitKnown')), subtitle: Text(t('keys.kitKnownHint'))),
              ],
            ),
          ),
          Section(t('keys.kindOfNew')),
          _kinds(),
          FilledButton(
            onPressed: _isKnown == null
                ? null
                // Whoever wants a stricter one wants that no kit opens an old copy alone.
                : () => _go(_isKnown! || (_isStrict && !_wasStrict) ? _Step.advice : _Step.ask),
            child: Text(t('common.continue')),
          ),
        ],
      ),
      _Step.advice => FormPage(
        title: t('keys.kitNotEnough'),
        step: vault,
        onBack: () => _go(_Step.why),
        children: [
          Text(
            !_isKnown!
                ? t('keys.kitFound', {...old})
                : _wasStrict
                ? t('keys.kitKnownStrict', {...old})
                : t('keys.kitKnownNormal', {...old}),
          ),
          Text(_isKnown! ? t('keys.adviceKnown') : t('keys.advice')),
          FilledButton(
            onPressed: () =>
                Navigator.of(context)
                    .push(MaterialPageRoute<void>(builder: (_) => CopyToFreshPage(fromVault: widget.vault))),
            child: Text(t('keys.copyAll')),
          ),
          OutlinedButton(onPressed: () => _go(_Step.ask), child: Text(t('keys.onlyKit'))),
        ],
      ),
      _Step.choose => FormPage(
        title: t('kit.choose'),
        step: _isFirst ? t('start.step', {'number': 2}) : vault,
        onBack: isBusy ? null : _leave,
        children: [
          Text(t('kit.about')),
          _kinds(),
          ?failed,
          BusyButton(text: t('kit.make'), isBusy: isBusy, onPressed: _isFirst ? _make : () => _go(_Step.ask)),
          if (_isFirst) TextButton(onPressed: isBusy ? null : _leave, child: Text(t('common.skipForNow'))),
        ],
      ),
      _Step.ask => FormPage(
        title: t('keys.ask'),
        step: vault,
        onBack: isBusy ? null : () => _go(_hasOld ? _Step.why : _Step.choose),
        children: [
          Text(t('keys.askAbout')),
          PasswordField(
            controller: _password,
            autofocus: true,
            error: problem == Problem.wrongCredential ? t('lock.wrong') : null,
            onChanged: () => setState(() => this.problem = null),
            onSubmitted: _make,
          ),
          ?failed,
          BusyButton(text: t('kit.make'), isBusy: isBusy, onPressed: _make),
        ],
      ),
      _Step.show => FormPage(
        title: t('kit.title', {'id': kit!.id}),
        step: _isFirst ? t('start.step', {'number': 3}) : vault,
        onBack: _leave,
        children: [
          Text(kit.isStrict ? t('kit.showStrict') : t('kit.showNormal')),
          Semantics(
            label: '${t('kit.code')}: ${kit.code.split('').join(' ')}',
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
              label: t('kit.qrCode'),
              child: CustomPaint(size: const Size.square(200), painter: _Squares(kit)),
            ),
          ),
          Text(t('kit.keep')),
          Warning(title: t('kit.needsBackup'), text: t('kit.needsBackupAbout')),
          if (problem != null) ProblemText(problem),
          if (Shell.capabilitiesOf(context).printing)
            OutlinedButton.icon(
              onPressed: isBusy ? null : () => _print(vault),
              icon: const Icon(Icons.print_outlined),
              label: Text(t('kit.print')),
            ),
          FilledButton(onPressed: _ask, child: Text(t('kit.saved'))),
          TextButton(onPressed: _leave, child: Text(t('common.skipForNow'))),
        ],
      ),
      _Step.check => FormPage(
        title: t('kit.check'),
        step: vault,
        onBack: isBusy ? null : () => _go(_Step.show),
        children: [
          Text(t('kit.find', {'id': kit!.id, 'vault': vault, 'number': _asked + 1})),
          TextField(
            controller: _typed,
            autofocus: true,
            autocorrect: false,
            enableSuggestions: false,
            enableIMEPersonalizedLearning: false,
            textCapitalization: TextCapitalization.characters,
            decoration: InputDecoration(
              labelText: t('kit.group', {'number': _asked + 1, 'all': _groups.length}),
              errorText: _error,
              errorMaxLines: 4,
            ),
            onChanged: (_) => setState(() => _error = null),
            onSubmitted: (_) => _check(),
          ),
          if (problem != null) ProblemText(problem, title: t('kit.notNoted')),
          BusyButton(text: t('kit.confirm'), isBusy: isBusy, onPressed: _check),
          TextButton(onPressed: isBusy ? null : () => _go(_Step.show), child: Text(t('kit.showAgain'))),
        ],
      ),
      _Step.skip => FormPage(
        title: t('kit.skip'),
        step: vault,
        onBack: () => _go(kit == null ? _Step.choose : _Step.show),
        children: [
          Warning(
            title: _wasStrict ? t('kit.newNotSaved') : t('kit.canLose'),
            text: !_hasOld
                ? t('kit.skipFirst', {'vault': vault})
                : _wasStrict
                ? t('kit.skipStrict', {...old})
                : t('keys.unsavedNormal', {...old}),
          ),
          Text(_hasOld ? t('kit.marked', {'vault': vault}) : t('kit.staysMarked', {'vault': vault})),
          FilledButton(onPressed: () => _go(kit == null ? _Step.choose : _Step.show), child: Text(t('kit.backToKit'))),
          TextButton(onPressed: widget.onDone, child: Text(t('kit.skipNow'))),
        ],
      ),
      _Step.done => FormPage(
        title: t('keys.kitSaved'),
        step: vault,
        onBack: widget.onDone,
        children: [
          Text(_wasStrict ? t('keys.savedStrict', {...old}) : t('keys.savedNormal', {...old})),
          FilledButton(onPressed: widget.onDone, child: Text(t('common.done'))),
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
