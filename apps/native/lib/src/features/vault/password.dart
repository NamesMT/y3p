import 'package:material_ui/material_ui.dart';

import '../../app/shell.dart';
import '../../rust/dart.dart';
import '../../rust/dart/keys.dart';
import '../../rust/problem.dart';
import '../../ui/parts.dart';
import '../../ui/texts.dart';
import '../backup/fresh.dart';

/// Two fields for a new master password. It gives the password only when both agree and the user insists on a weak
/// one.
class NewPassword extends StatefulWidget {
  const NewPassword({
    super.key,
    required this.button,
    required this.isBusy,
    required this.onSubmitted,
    this.check,
    this.problem,
    this.problemTitle,
  });

  final String button;
  final bool isBusy;
  final ValueChanged<String> onSubmitted;

  /// Whether the other fields of the page are filled in
  final bool Function()? check;
  final Object? problem;
  final String? problemTitle;

  @override
  State<NewPassword> createState() => _NewPasswordState();
}

class _NewPasswordState extends State<NewPassword> {
  final _password = TextEditingController();
  final _again = TextEditingController();
  bool _isShown = false;

  /// The user was told that the password is weak, and it is still the same.
  bool _isWeak = false;
  String? _suggested;
  String? _passwordError;
  String? _againError;

  void _forget() => setState(() {
    _isWeak = false;
    _passwordError = null;
    _againError = null;
  });

  Future<void> _suggest() async {
    final words = await randomWords(count: 5);
    if (!mounted) return;
    _password.text = words;
    // Who types the words once remembers them better.
    _again.clear();
    _forget();
    setState(() {
      _isShown = true;
      _suggested = words;
    });
  }

  Future<void> _submit({bool isSure = false}) async {
    if (widget.isBusy) return;
    final password = _password.text;
    final strength = await passwordStrength(password: password);
    if (!mounted || password != _password.text) return;
    final isChecked = widget.check?.call() ?? true;
    setState(() {
      if (strength == PasswordStrength.refused) {
        _passwordError = t('start.tooShort');
      } else if (password != _again.text) {
        _againError = t('start.different');
      } else {
        _isWeak = strength == PasswordStrength.weak && !isSure;
      }
    });
    if (isChecked && _passwordError == null && _againError == null && !_isWeak) widget.onSubmitted(password);
  }

  @override
  void dispose() {
    _password.dispose();
    _again.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => Column(
    crossAxisAlignment: CrossAxisAlignment.stretch,
    spacing: 16,
    children: [
      PasswordField(
        controller: _password,
        isShown: _isShown,
        onShown: (isShown) => setState(() => _isShown = isShown),
        onChanged: _forget,
        error: _passwordError,
        hint: _suggested != null && _suggested == _password.text ? t('start.suggested') : t('start.passwordHint'),
      ),
      OutlinedButton(onPressed: widget.isBusy ? null : _suggest, child: Text(t('start.suggest'))),
      PasswordField(
        controller: _again,
        label: t('start.confirmPassword'),
        isShown: _isShown,
        onShown: (isShown) => setState(() => _isShown = isShown),
        onChanged: _forget,
        error: _againError,
        onSubmitted: _submit,
      ),
      if (widget.problem case final problem?) ProblemText(problem, title: widget.problemTitle),
      if (_isWeak) ...[
        Warning(title: t('start.weak'), text: t('start.weakAbout')),
        FilledButton(
          onPressed: () {
            _password.clear();
            _again.clear();
            _forget();
          },
          child: Text(t('start.chooseLonger')),
        ),
        OutlinedButton(onPressed: () => _submit(isSure: true), child: Text(t('start.useAnyway'))),
      ] else
        BusyButton(text: widget.button, isBusy: widget.isBusy, onPressed: _submit),
    ],
  );
}

/// After a vault was opened with a normal kit: its master password is probably forgotten.
class SetPassword extends StatefulWidget {
  const SetPassword({super.key, required this.vault, required this.kit, required this.onDone});

  final String vault;
  final String kit;
  final VoidCallback onDone;

  @override
  State<SetPassword> createState() => _SetPasswordState();
}

class _SetPasswordState extends State<SetPassword> with Try {
  bool _isDone = false;

  void _set(String password) => attempt(() async {
    await setPassword(vault: widget.vault, kit: widget.kit, newPassword: password);
    if (mounted) setState(() => _isDone = true);
  });

  @override
  Widget build(BuildContext context) {
    final vault = isolated(nameOf(Shell.of(context).vault(widget.vault)!));
    if (_isDone) {
      return FormPage(
        title: t('keys.passwordChanged'),
        step: vault,
        children: [
          Text(t('keys.setDone', {'vault': vault})),
          FilledButton(onPressed: widget.onDone, child: Text(t('common.done'))),
        ],
      );
    }
    return FormPage(
      title: t('keys.set'),
      step: vault,
      onBack: isBusy ? null : widget.onDone,
      children: [
        Text(t('keys.setAbout', {'vault': vault})),
        NewPassword(
          button: t('keys.setPassword'),
          isBusy: isBusy,
          onSubmitted: _set,
          problem: problem == Problem.maybeSaved ? null : problem,
          problemTitle: t('keys.passwordNotChanged'),
        ),
        if (problem == Problem.maybeSaved) Warning(title: t('keys.resetUnknown')),
        TextButton(onPressed: isBusy ? null : widget.onDone, child: Text(t('common.notNow'))),
      ],
    );
  }
}

enum _Step { why, advice, ask, choose, done }

/// Asks why first, because a new password locks out nobody who has an old copy of the vault.
class ChangePassword extends StatefulWidget {
  const ChangePassword({super.key, required this.vault});

  final String vault;

  @override
  State<ChangePassword> createState() => _ChangePasswordState();
}

class _ChangePasswordState extends State<ChangePassword> with Try {
  final _old = TextEditingController();
  _Step _step = _Step.why;
  bool? _isKnown;

  /// Of the kit: `strict`, `normal` or `none`
  String _kit = 'none';

  @override
  void initState() {
    super.initState();
    safety(vault: widget.vault).then((now) {
      if (mounted && now.kit != null) setState(() => _kit = now.isStrict ? 'strict' : 'normal');
    }, onError: (_) {});
  }

  void _go(_Step step) => setState(() {
    _step = step;
    problem = null;
  });

  void _change(String password) => attempt(() async {
    try {
      await changePassword(vault: widget.vault, password: _old.text, newPassword: password);
      _old.clear();
      if (mounted) _go(_Step.done);
    } on Problem catch (problem) {
      // The old one is asked for on the page before.
      if (mounted && (problem == Problem.wrongCredential || problem == Problem.tooSoon)) _go(_Step.ask);
      rethrow;
    }
  });

  @override
  void dispose() {
    _old.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final vault = isolated(nameOf(Shell.of(context).vault(widget.vault)!));
    void leave() => Navigator.of(context).pop();
    return switch (_step) {
      _Step.why => FormPage(
        title: t('keys.whyPassword'),
        step: vault,
        onBack: leave,
        children: [
          RadioGroup<bool>(
            groupValue: _isKnown,
            onChanged: (isKnown) => setState(() => _isKnown = isKnown),
            child: Column(
              children: [
                RadioListTile(
                  value: false,
                  title: Text(t('keys.another')),
                  subtitle: Text(t('keys.anotherPasswordHint')),
                ),
                RadioListTile(
                  value: true,
                  title: Text(t('keys.passwordKnown')),
                  subtitle: Text(t('keys.passwordKnownHint')),
                ),
              ],
            ),
          ),
          FilledButton(
            onPressed: _isKnown == null ? null : () => _go(_isKnown! ? _Step.advice : _Step.ask),
            child: Text(t('common.continue')),
          ),
        ],
      ),
      _Step.advice => FormPage(
        title: t('keys.passwordNotEnough'),
        step: vault,
        onBack: () => _go(_Step.why),
        children: [
          Text(t('keys.passwordNotEnoughAbout', {'vault': vault})),
          Text(t('keys.adviceKnown')),
          FilledButton(
            onPressed: () =>
                Navigator.of(context)
                    .push(MaterialPageRoute<void>(builder: (_) => CopyToFreshPage(fromVault: widget.vault))),
            child: Text(t('keys.copyAll')),
          ),
          OutlinedButton(onPressed: () => _go(_Step.ask), child: Text(t('keys.onlyPassword'))),
        ],
      ),
      _Step.ask => FormPage(
        title: t('keys.ask'),
        step: vault,
        onBack: () => _go(_Step.why),
        children: [
          Text(t('keys.askAbout')),
          PasswordField(
            controller: _old,
            autofocus: true,
            onChanged: () => setState(() => problem = null),
            onSubmitted: () => _old.text.isEmpty ? null : _go(_Step.choose),
          ),
          if (problem case final problem?) ProblemText(problem),
          Hint(t('keys.askForgot')),
          FilledButton(
            onPressed: _old.text.isEmpty ? null : () => _go(_Step.choose),
            child: Text(t('common.continue')),
          ),
        ],
      ),
      _Step.choose => FormPage(
        title: t('keys.choosePassword'),
        step: vault,
        onBack: isBusy ? null : () => _go(_Step.ask),
        children: [
          Text(t('keys.chooseAbout', {'kit': _kit})),
          NewPassword(
            button: t('common.changePassword'),
            isBusy: isBusy,
            onSubmitted: _change,
            problem: problem == Problem.maybeSaved ? null : problem,
            problemTitle: t('keys.passwordNotChanged'),
          ),
          if (problem == Problem.maybeSaved) Warning(title: t('keys.passwordUnknown')),
        ],
      ),
      _Step.done => FormPage(
        title: t('keys.passwordChanged'),
        step: vault,
        onBack: leave,
        children: [
          Text(t('keys.changedAbout', {'kit': _kit, 'vault': vault})),
          FilledButton(onPressed: leave, child: Text(t('common.done'))),
        ],
      ),
    };
  }
}
