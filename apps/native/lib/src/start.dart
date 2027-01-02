import 'package:material_ui/material_ui.dart';

import 'parts.dart';
import 'restore.dart';
import 'rust/dart.dart';

enum _Step { welcome, create, restore }

/// There is no vault here yet, or none any more.
class Start extends StatefulWidget {
  const Start({
    super.key,
    required this.isLost,
    required this.deviceName,
    required this.onCreating,
    required this.onRestored,
  });

  /// There were vaults here before.
  final bool isLost;
  final String deviceName;

  /// With the password of the vault that is made now, and with nothing if that fails.
  final ValueChanged<String?> onCreating;
  final ValueChanged<Restored> onRestored;

  @override
  State<Start> createState() => _StartState();
}

class _StartState extends State<Start> {
  _Step _step = _Step.welcome;

  void _go(_Step step) => setState(() => _step = step);

  @override
  Widget build(BuildContext context) => switch (_step) {
    _Step.welcome => FormPage(
      title: widget.isLost ? 'Your vaults are gone' : 'Welcome to y3p',
      children: [
        Text(
          widget.isLost
              ? 'The vaults that were saved on this device are gone. Restore them from your last backup.'
              : 'Keep your codes, passwords and tokens in an encrypted vault on this device. There is no account, '
                    'and nothing is sent anywhere.',
        ),
        if (widget.isLost) ...[
          FilledButton(onPressed: () => _go(_Step.restore), child: const Text('Restore a backup')),
          OutlinedButton(onPressed: () => _go(_Step.create), child: const Text('Create a vault')),
        ] else ...[
          FilledButton(onPressed: () => _go(_Step.create), child: const Text('Create a vault')),
          OutlinedButton(onPressed: () => _go(_Step.restore), child: const Text('Restore a backup')),
        ],
        const Hint('This version has no sync yet, so it can’t join a synced vault.'),
      ],
    ),
    _Step.create => _CreateVault(
      deviceName: widget.deviceName,
      onCreating: widget.onCreating,
      onBack: () => _go(_Step.welcome),
    ),
    _Step.restore => Restore(
      deviceName: widget.deviceName,
      onRestored: widget.onRestored,
      onBack: () => _go(_Step.welcome),
    ),
  };
}

class _CreateVault extends StatefulWidget {
  const _CreateVault({required this.deviceName, required this.onCreating, required this.onBack});

  final String deviceName;
  final ValueChanged<String?> onCreating;
  final VoidCallback onBack;

  @override
  State<_CreateVault> createState() => _CreateVaultState();
}

class _CreateVaultState extends State<_CreateVault> {
  final _name = TextEditingController(text: 'Personal');
  late final _device = TextEditingController(text: widget.deviceName);
  final _password = TextEditingController();
  final _again = TextEditingController();
  bool _isShown = false;
  bool _isBusy = false;

  /// The user was told that the password is weak, and it is still the same.
  bool _isWeak = false;
  bool _wasSuggested = false;
  bool _isChecked = false;
  String? _passwordError;
  String? _againError;
  Object? _problem;

  @override
  void initState() {
    super.initState();
    _password.addListener(_forget);
    _again.addListener(_forget);
  }

  void _forget() => setState(() {
    _isWeak = false;
    _passwordError = null;
    _againError = null;
  });

  Future<void> _suggest() async {
    final words = await randomWords();
    if (!mounted) return;
    _password.text = words;
    // Who types the words once remembers them better.
    _again.clear();
    setState(() {
      _isShown = true;
      _wasSuggested = true;
    });
  }

  Future<void> _create({bool isSure = false}) async {
    if (_isBusy) return;
    final password = _password.text;
    final strength = await passwordStrength(password: password);
    if (!mounted || password != _password.text) return;
    setState(() {
      _isChecked = true;
      _problem = null;
      if (strength == PasswordStrength.refused) {
        _passwordError = 'Use at least 8 characters.';
      } else if (password != _again.text) {
        _againError = 'This is not the same password. Type it again.';
      } else {
        _isWeak = strength == PasswordStrength.weak && !isSure;
      }
    });
    if (_passwordError != null || _againError != null || _isWeak) return;
    final [name, device] = [_name.text.trim(), _device.text.trim()];
    if (name.isEmpty || device.isEmpty) return;
    setState(() => _isBusy = true);
    final onCreating = widget.onCreating;
    // Before the vault is there: the kit comes next, and not its empty list.
    onCreating(password);
    try {
      await create(name: name, deviceName: device, password: password);
    } catch (problem) {
      onCreating(null);
      if (mounted) setState(() => _problem = problem);
    }
    if (mounted) setState(() => _isBusy = false);
  }

  @override
  void dispose() {
    for (final field in [_name, _device, _password, _again]) {
      field.dispose();
    }
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    String? missing(TextEditingController field, String text) => _isChecked && field.text.trim().isEmpty ? text : null;
    return FormPage(
      title: 'Your first vault',
      step: 'Step 1 of 3',
      onBack: _isBusy ? null : widget.onBack,
      children: [
        TextField(
          controller: _name,
          decoration: InputDecoration(labelText: 'Vault name', errorText: missing(_name, 'Give the vault a name.')),
          onChanged: (_) => setState(() {}),
        ),
        TextField(
          controller: _device,
          decoration: InputDecoration(
            labelText: 'Device name',
            errorText: missing(_device, 'Give this device a name.'),
          ),
          onChanged: (_) => setState(() {}),
        ),
        PasswordField(
          controller: _password,
          isShown: _isShown,
          onShown: (isShown) => setState(() => _isShown = isShown),
          error: _passwordError,
          hint: _wasSuggested
              ? 'Write these words down and keep them safe until you know them by heart. Nobody can reset this '
                    'password. Then type them again below.'
              : 'At least 8 characters. We recommend 5 random words.',
        ),
        OutlinedButton(onPressed: _isBusy ? null : _suggest, child: const Text('Suggest 5 random words')),
        PasswordField(
          controller: _again,
          label: 'Confirm password',
          isShown: _isShown,
          onShown: (isShown) => setState(() => _isShown = isShown),
          error: _againError,
          onSubmitted: _create,
        ),
        if (_problem case final problem?) ProblemText(problem),
        if (_isWeak) ...[
          const Warning(
            title: 'This password is easy to guess.',
            text:
                'If someone gets a copy of your vault, they can keep guessing without limit. We recommend 5 random '
                'words, or at least 10 random characters.',
          ),
          FilledButton(
            onPressed: () {
              _password.clear();
              _again.clear();
            },
            child: const Text('Choose a longer one'),
          ),
          OutlinedButton(onPressed: () => _create(isSure: true), child: const Text('Use it anyway')),
        ] else
          FilledButton(onPressed: _isBusy ? null : _create, child: Text(_isBusy ? 'Creating…' : 'Create vault')),
      ],
    );
  }
}
