import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../app/shell.dart';
import '../../platform/biometrics.dart';
import '../../rust/dart.dart';
import '../../rust/dart/keys.dart';
import '../../rust/dart/safety.dart';
import '../../rust/problem.dart';
import '../../ui/parts.dart';
import '../../ui/texts.dart';

/// Counts how long the next try has to wait, after several wrong ones.
mixin Wait<T extends StatefulWidget> on State<T> {
  Timer? _tick;
  int wait = 0;

  Future<void> lookAtWait(String vault) async {
    final int ms;
    try {
      ms = await waitMs(vault: vault);
    } on Problem catch (error) {
      // A vault found only in the second copy has no counter.
      if (error == Problem.noVault || error == Problem.notOpen) return;
      rethrow;
    }
    if (!mounted) return;
    setState(() => wait = (ms / 1000).ceil());
    _tick?.cancel();
    if (ms > 0) _tick = Timer(const Duration(seconds: 1), () => unawaited(lookAtWait(vault)));
  }

  @override
  void dispose() {
    _tick?.cancel();
    super.dispose();
  }
}

/// Asks for what opens the vault.
class Unlock extends StatefulWidget {
  const Unlock({super.key, required this.vault, this.failure});
  final Object? failure;

  final VaultState vault;

  @override
  State<Unlock> createState() => _UnlockState();
}

class _UnlockState extends State<Unlock> with Try, Wait {
  final _password = TextEditingController();

  /// The user has only the kit.
  bool _isRecovering = false;
  bool _isOver = false;

  String get _id => widget.vault.id;
  bool get _canUseFinger =>
      Shell.capabilitiesOf(context).biometrics &&
      widget.vault.two == null &&
      widget.vault.hasFingerprint &&
      !widget.vault.isPasswordDue &&
      !_isOver;

  @override
  void initState() {
    super.initState();
    unawaited(lookAtWait(_id));
    // Nobody wants to press a button first. But not behind a screen that is off.
    if (_canUseFinger) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted && WidgetsBinding.instance.lifecycleState == AppLifecycleState.resumed) unawaited(_useFinger());
      });
    }
  }

  Future<void> _useFinger() => attempt(() async {
    final answer = await unlockWithFinger(_id, t('native.unlock'));
    if (!mounted || answer == Finger.done || answer == Finger.no) return;
    if (answer == Finger.failed) throw Problem.unavailable;
    setState(() => _isOver = true);
    await dropFingerprint(vault: _id);
    await forgetFinger(_id);
  });

  Future<void> _unlock() async {
    if (_password.text.isEmpty || wait > 0) return;
    await attempt(() async {
      // The list takes this place when Rust says that the vault is open.
      if (widget.vault.two != null) return openStates(vault: _id, password: _password.text);
      await unlock(vault: _id, password: _password.text);
    });
    if (!mounted) return;
    if (problem == Problem.tooSoon) setState(() => problem = null);
    unawaited(lookAtWait(_id));
  }

  @override
  void dispose() {
    _password.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    if (_isRecovering) {
      return _Recover(vault: widget.vault, onBack: () => setState(() => _isRecovering = false));
    }
    final Shell(:vaults, :choose) = Shell.of(context);
    final name = nameOf(widget.vault);
    return FormPage(
      title: t('lock.title'),
      children: [
        if (vaults.length > 1)
          Choose(
            label: t('vault.label'),
            hint: t('lock.ownPassword'),
            value: _id,
            all: {for (final vault in vaults) vault.id: nameOf(vault)},
            onChanged: isBusy ? null : choose,
          )
        else
          Text(widget.vault.name == null ? t('lock.encrypted') : isolated(name)),
        if (widget.failure case final error?) ProblemText(error),
        if (widget.vault.two case final two?) ...[
          Warning(
            title: two.hereMs == null ? t('compare.secondCopy') : t('native.twoStates'),
            text: two.hereMs == null ? t('compare.savedAt', {'date': momentText(two.copyMs)}) : t('compare.chooseOne'),
          ),
          OutlinedButton(onPressed: isBusy ? null : Shell.of(context).addVault, child: Text(t('start.restore'))),
        ],
        if (_isOver) Warning(title: t('lock.passkeyDue'), text: t('native.fingerOver')),
        if (Shell.capabilitiesOf(context).biometrics && widget.vault.hasFingerprint && widget.vault.isPasswordDue)
          Warning(title: t('lock.passkeyDue'), text: t('lock.passkeyDueAbout'), isQuiet: true),
        if (_canUseFinger)
          FilledButton.icon(
            onPressed: isBusy ? null : _useFinger,
            icon: const Icon(Icons.fingerprint),
            label: Text(t('native.finger')),
          ),
        PasswordField(
          controller: _password,
          autofocus: !_canUseFinger,
          onChanged: () => setState(() => problem = null),
          onSubmitted: _unlock,
          error: problem == Problem.wrongCredential ? t('lock.wrong') : null,
        ),
        if (problem case final problem? when problem != Problem.wrongCredential)
          ProblemText(problem, title: t('lock.failed')),
        BusyButton(
          text: isBusy
              ? t('lock.unlocking')
              : wait > 0
              ? t('lock.wait', {'number': wait})
              : t('common.unlock'),
          isBusy: isBusy,
          isMain: !_canUseFinger,
          onPressed: wait > 0 ? null : _unlock,
        ),
        TextButton(
          onPressed: isBusy ? null : () => setState(() => _isRecovering = true),
          child: Text(t('lock.recover')),
        ),
      ],
    );
  }
}

/// Opens a locked vault with the code of its kit.
class _Recover extends StatefulWidget {
  const _Recover({required this.vault, required this.onBack});

  final VaultState vault;
  final VoidCallback onBack;

  @override
  State<_Recover> createState() => _RecoverState();
}

class _RecoverState extends State<_Recover> with Try, Wait {
  final _code = TextEditingController();
  final _password = TextEditingController();
  bool _isStrict = false;

  @override
  void initState() {
    super.initState();
    unawaited(lookAtWait(widget.vault.id));
  }

  Future<void> _open() async {
    if (wait > 0) return;
    final Shell(:forgotPassword) = Shell.of(context);
    final id = widget.vault.id;
    await attempt(() async {
      final isStrict = await isStrictKit(kit: _code.text);
      if (!mounted) return;
      // It needs the password too, so it is asked for now.
      if (isStrict && !_isStrict) return setState(() => _isStrict = true);
      if (widget.vault.two != null) return openStates(vault: id, kit: _code.text, password: _password.text);
      if (isStrict) {
        await unlockWithKit(vault: id, kit: _code.text, password: _password.text);
      } else {
        await forgotPassword(id, _code.text);
      }
    });
    if (mounted) unawaited(lookAtWait(id));
  }

  @override
  void dispose() {
    _code.dispose();
    _password.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final wrong = _isStrict ? t('errors.wrongKitAndPassword') : t('errors.wrongKit');
    return FormPage(
      title: t('lock.recover'),
      step: isolated(nameOf(widget.vault)),
      onBack: isBusy ? null : widget.onBack,
      children: [
        Text(_isStrict ? t('lock.strict') : t('lock.typeCode')),
        KitField(
          controller: _code,
          error: problem == Problem.wrongCredential && !_isStrict ? wrong : null,
          onChanged: () => setState(() {
            _isStrict = false;
            problem = null;
          }),
          onSubmitted: _open,
        ),
        if (_isStrict)
          PasswordField(
            controller: _password,
            autofocus: true,
            error: problem == Problem.wrongCredential ? wrong : null,
            onChanged: () => setState(() => problem = null),
            onSubmitted: _open,
          ),
        if (problem case final problem? when problem != Problem.wrongCredential)
          ProblemText(problem, title: t('lock.notOpened')),
        BusyButton(
          text: wait > 0 ? t('lock.wait', {'number': wait}) : t('lock.openVault'),
          isBusy: isBusy,
          onPressed: wait > 0 ? null : _open,
        ),
      ],
    );
  }
}

/// For the code of a recovery kit. It counts what was typed.
class KitField extends StatelessWidget {
  const KitField({super.key, required this.controller, this.error, this.onChanged, this.onSubmitted});

  final TextEditingController controller;
  final String? error;
  final VoidCallback? onChanged;
  final VoidCallback? onSubmitted;

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: controller,
    builder: (_, _) => PasswordField(
      controller: controller,
      label: t('common.kitCode'),
      hint: t('common.kitCodeHint', {'number': symbolsOf(controller.text).length}),
      error: error,
      onChanged: onChanged,
      onSubmitted: onSubmitted,
    ),
  );
}

/// What counts of a kit code that was typed.
String symbolsOf(String typed) =>
    typed.replaceAll(RegExp(r'[\s-]'), '').toUpperCase().replaceAll('O', '0').replaceAll(RegExp('[IL]'), '1');
