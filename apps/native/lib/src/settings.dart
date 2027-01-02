import 'dart:async';

import 'package:material_ui/material_ui.dart';

import 'parts.dart';
import 'password.dart';
import 'rust/dart/keys.dart';
import 'rust/dart/settings.dart';
import 'rust/problem.dart';
import 'rust/settings.dart';
import 'shell.dart';
import 'system.dart';
import 'texts.dart';
import 'vaults.dart';

const _same = Object();

extension But on Settings {
  /// The same with some changes
  Settings but({
    int? lockAfter,
    bool? lockWithScreen,
    bool? allowScreenshots,
    Object? clearAfter = _same,
    int? hideAfter,
    Object? passwordReminder = _same,
    bool? showsCodes,
    Object? language = _same,
    String? look,
    String? mode,
  }) => Settings(
    lockAfter: lockAfter ?? this.lockAfter,
    allowScreenshots: allowScreenshots ?? this.allowScreenshots,
    lockWithScreen: lockWithScreen ?? this.lockWithScreen,
    clearAfter: clearAfter == _same ? this.clearAfter : clearAfter as int?,
    hideAfter: hideAfter ?? this.hideAfter,
    passwordReminder: passwordReminder == _same ? this.passwordReminder : passwordReminder as int?,
    showsCodes: showsCodes ?? this.showsCodes,
    language: language == _same ? this.language : language as String?,
    look: look ?? this.look,
    mode: mode ?? this.mode,
  );
}

class LookChoice extends StatelessWidget {
  const LookChoice({super.key, required this.value, required this.onChanged});

  final String value;
  final ValueChanged<String> onChanged;

  @override
  Widget build(BuildContext context) => Choose(
    label: t('start.look'),
    value: value,
    all: {
      for (final look in const ['calm', 'compact', 'large']) look: t('look.name', {'look': look}),
    },
    onChanged: onChanged,
  );
}

class SettingsPage extends StatefulWidget {
  const SettingsPage({super.key, required this.vault});

  final String vault;

  @override
  State<SettingsPage> createState() => _SettingsPageState();
}

class _SettingsPageState extends State<SettingsPage> with Try {
  bool _hasFinger = false;

  @override
  void initState() {
    super.initState();
    hasFinger().then((has) {
      if (mounted) setState(() => _hasFinger = has);
    });
  }

  void _change(Settings settings) => attempt(() => changeSettings(settings: settings));

  void _open(Widget page) => unawaited(Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => page)));

  void _setFinger(bool isOn) {
    if (isOn) return _open(AddFinger(vault: widget.vault));
    unawaited(
      attempt(() async {
        await dropFingerprint(vault: widget.vault);
        await forgetFinger(widget.vault);
      }),
    );
  }

  @override
  Widget build(BuildContext context) {
    final shell = Shell.of(context);
    final settings = shell.settings;
    final vault = shell.vault(widget.vault);
    if (vault == null) return const Scaffold();
    Widget toggle(String title, bool value, ValueChanged<bool>? onChanged, [String? hint]) => SwitchListTile(
      contentPadding: EdgeInsets.zero,
      value: value,
      onChanged: onChanged,
      title: Text(title),
      subtitle: hint == null ? null : Text(hint),
    );
    Widget link(IconData icon, String title, Widget page) => ListTile(
      contentPadding: EdgeInsets.zero,
      leading: Icon(icon),
      title: Text(title),
      trailing: const Icon(Icons.chevron_right),
      onTap: () => _open(page),
    );
    return FormPage(
      title: t('settings.title'),
      onBack: () => Navigator.of(context).pop(),
      children: [
        if (problem case final problem?) ProblemText(problem, title: t('settings.notChanged')),
        Section(t('settings.unlocking')),
        toggle(
          t('native.finger'),
          vault.hasFingerprint,
          _hasFinger || vault.hasFingerprint ? _setFinger : null,
          _hasFinger ? t('native.fingerHint') : t('native.fingerNone'),
        ),
        Choose(
          label: t('native.lockAfter'),
          hint: t('native.lockAfterHint'),
          value: settings.lockAfter,
          all: {
            1: t('settings.clearTime', {'time': 60}),
            for (final minutes in const [5, 30, 60, 240]) minutes: t('vault.lockAfter', {'time': minutes}),
          },
          onChanged: (minutes) => _change(settings.but(lockAfter: minutes)),
        ),
        toggle(
          t('native.lockWithScreen'),
          settings.lockWithScreen,
          (isOn) => _change(settings.but(lockWithScreen: isOn)),
        ),
        toggle(
          t('settings.showName'),
          vault.showsName,
          (isOn) => attempt(() => showName(vault: widget.vault, isShown: isOn)),
          t('settings.showNameHint'),
        ),
        link(Icons.password, t('common.changePassword'), ChangePassword(vault: widget.vault)),
        link(Icons.login_outlined, t('native.autofillTitle'), const AutofillPage()),
        link(Icons.inventory_2_outlined, t('vaults.manage'), const ManageVaults()),
        Section(t('settings.look')),
        Choose(
          label: t('look.language'),
          value: settings.language,
          all: {null: t('look.likeComputer'), ...languages},
          onChanged: (language) => _change(settings.but(language: language)),
        ),
        LookChoice(
          value: settings.look,
          onChanged: (look) => _change(settings.but(look: look)),
        ),
        Choose(
          label: t('look.brightness'),
          value: settings.mode,
          all: {'system': t('look.likeComputer'), 'light': t('look.light'), 'dark': t('look.dark')},
          onChanged: (mode) => _change(settings.but(mode: mode)),
        ),
        toggle(
          t('look.showCodes'),
          settings.showsCodes,
          (isOn) => _change(settings.but(showsCodes: isOn)),
          t('native.showCodesHint'),
        ),
        Section(t('settings.advanced')),
        toggle(
          t('native.screenshots'),
          settings.allowScreenshots,
          (isOn) => _change(settings.but(allowScreenshots: isOn)),
          t('native.screenshotsAbout'),
        ),
        Choose(
          label: t('settings.clearAfter'),
          hint: settings.clearAfter == null ? t('settings.clearNever') : t('native.clearLimits'),
          value: settings.clearAfter,
          all: {
            for (final seconds in const [15, 30, 60, null])
              seconds: t('settings.clearTime', {'time': seconds ?? 'never'}),
          },
          onChanged: (seconds) => _change(settings.but(clearAfter: seconds)),
        ),
        Choose(
          label: t('settings.hideAfter'),
          value: settings.hideAfter,
          all: {
            for (final seconds in const [10, 30, 60, 120]) seconds: t('settings.hideTime', {'time': seconds}),
          },
          onChanged: (seconds) => _change(settings.but(hideAfter: seconds)),
        ),
        Choose(
          label: t('settings.passwordReminder'),
          hint: settings.passwordReminder == null
              ? t('settings.passwordReminderNever')
              : t('settings.passwordReminderHint'),
          value: settings.passwordReminder,
          all: {
            for (final days in const [1, 7, 30, 90, null])
              days: t('settings.passwordReminderTime', {'days': days ?? 'never'}),
          },
          onChanged: (days) => _change(settings.but(passwordReminder: days)),
        ),
        ListTile(
          contentPadding: EdgeInsets.zero,
          leading: const Icon(Icons.description_outlined),
          title: Text(t('look.licences')),
          trailing: const Icon(Icons.chevron_right),
          onTap: () => showLicensePage(context: context, applicationName: 'y3p', useRootNavigator: false),
        ),
      ],
    );
  }
}

/// Says what a fingerprint means, and asks for the password once.
class AddFinger extends StatefulWidget {
  const AddFinger({super.key, required this.vault});

  final String vault;

  @override
  State<AddFinger> createState() => _AddFingerState();
}

class _AddFingerState extends State<AddFinger> with Try {
  final _password = TextEditingController();

  Future<void> _add() => attempt(() async {
    final navigator = Navigator.of(context);
    await startFingerprint(vault: widget.vault, password: _password.text);
    final answer = await addFinger(widget.vault);
    if (!mounted || answer == Finger.no) return;
    if (answer != Finger.done) throw Problem.unavailable;
    navigator.pop();
  });

  @override
  void dispose() {
    _password.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => FormPage(
    title: t('native.finger'),
    step: isolated(nameOf(Shell.of(context).vault(widget.vault)!)),
    onBack: isBusy ? null : () => Navigator.of(context).pop(),
    children: [
      Text(t('native.fingerAbout')),
      Warning(title: t('native.fingerOthers'), text: t('native.fingerOthersAbout')),
      PasswordField(
        controller: _password,
        error: problem == Problem.wrongCredential ? t('lock.wrong') : null,
        onChanged: () => setState(() => problem = null),
        onSubmitted: _add,
      ),
      if (problem case final problem? when problem != Problem.wrongCredential)
        ProblemText(problem, title: t('keys.passkeyNot')),
      BusyButton(text: t('keys.passkeyAdd'), isBusy: isBusy, onPressed: _add),
    ],
  );
}

class AutofillPage extends StatefulWidget {
  const AutofillPage({super.key});

  @override
  State<AutofillPage> createState() => _AutofillPageState();
}

class _AutofillPageState extends State<AutofillPage> {
  bool _noSettings = false;

  Future<void> _open() async {
    final ok = await openAutofillSettings();
    if (!ok && mounted) setState(() => _noSettings = true);
  }

  @override
  Widget build(BuildContext context) => FormPage(
    title: t('native.autofillTitle'),
    onBack: () => Navigator.of(context).pop(),
    children: [
      Text(t('native.autofillAbout')),
      FilledButton(onPressed: _open, child: Text(t('native.autofillOpen'))),
      if (_noSettings) Hint(t('native.autofillNoSettings')),
      Hint(t('native.autofillChrome')),
    ],
  );
}
