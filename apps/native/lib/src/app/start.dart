import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../features/backup/restore.dart';
import '../features/settings/settings.dart';
import '../features/sync/sync_join.dart';
import '../features/vault/password.dart';
import '../features/vault/vaults.dart';
import '../rust/dart.dart';
import '../rust/dart/keys.dart';
import '../rust/dart/settings.dart';
import '../ui/parts.dart';
import '../ui/texts.dart';
import 'shell.dart';

enum _Step { welcome, create, restore, join, removed }

/// The steps for a new vault, or for one from a backup: for the first one, for one more, or if all are gone.
class Start extends StatefulWidget {
  const Start({
    super.key,
    required this.onCompare,
    required this.isFirst,
    required this.deviceName,
    required this.onDone,
    required this.onRestored,
    required this.onJoined,
    this.onBack,
  });

  final void Function(String, List<int>) onCompare;
  final bool isFirst;
  final String deviceName;

  final void Function(String id, String password) onDone;

  /// With the kit, if the password was not typed
  final void Function(Restored restored, String? kit) onRestored;

  /// With the new vault's id after joining a synced vault
  final ValueChanged<String> onJoined;

  /// Nothing for the first vault
  final VoidCallback? onBack;

  @override
  State<Start> createState() => _StartState();
}

class _StartState extends State<Start> {
  _Step _step = _Step.welcome;
  int _removed = 0;

  @override
  void initState() {
    super.initState();
    unawaited(_count());
  }

  Future<void> _count() async {
    try {
      final all = await vaults();
      if (mounted) setState(() => _removed = all.where((vault) => vault.removedMs != null).length);
    } catch (_) {
      // There is no database yet.
    }
  }

  void _go(_Step step) {
    setState(() => _step = step);
    unawaited(_count());
  }

  void _toWelcome() => _go(_Step.welcome);

  Widget _welcome(BuildContext context) {
    final shell = Shell.of(context);
    final first = (_Step.create, t('start.create'));
    final second = (_Step.restore, t('start.restore'));
    return FormPage(
      title: widget.isFirst ? t('start.welcome') : t('native.oneMore'),
      onBack: widget.onBack,
      children: [
        if (widget.isFirst) ...[
          Text(t('start.about')),
          LookChoice(
            value: shell.settings.look,
            onChanged: (look) => changeSettings(settings: shell.settings.but(look: look)),
          ),
          Warning(title: t('start.keepCopy'), text: t('start.keepCopyAbout')),
        ],
        FilledButton(onPressed: () => _go(first.$1), child: Text(first.$2)),
        OutlinedButton(onPressed: () => _go(second.$1), child: Text(second.$2)),
        OutlinedButton(onPressed: () => _go(_Step.join), child: Text(t('start.join'))),
        if (_removed > 0)
          TextButton(onPressed: () => _go(_Step.removed), child: Text(t('vaults.stillHere', {'number': _removed}))),
      ],
    );
  }

  @override
  Widget build(BuildContext context) => switch (_step) {
    _Step.welcome => _welcome(context),
    _Step.create => _CreateVault(
      isFirst: widget.isFirst,
      deviceName: widget.deviceName,
      onDone: widget.onDone,
      onBack: _toWelcome,
    ),
    _Step.restore => Restore(
      onCompare: widget.onCompare,
      deviceName: widget.deviceName,
      onRestored: widget.onRestored,
      onBack: _toWelcome,
    ),
    _Step.join => JoinVaultPage(deviceName: widget.deviceName, onJoined: widget.onJoined, onBack: _toWelcome),
    _Step.removed => RemovedVaults(onBack: _toWelcome),
  };
}

class _CreateVault extends StatefulWidget {
  const _CreateVault({required this.isFirst, required this.deviceName, required this.onDone, required this.onBack});

  final bool isFirst;
  final String deviceName;
  final void Function(String id, String password) onDone;
  final VoidCallback onBack;

  @override
  State<_CreateVault> createState() => _CreateVaultState();
}

class _CreateVaultState extends State<_CreateVault> with Try {
  late final _name = TextEditingController(text: widget.isFirst ? t('start.personal') : t('start.passwords'));
  late final _device = TextEditingController(text: widget.deviceName);
  bool _isChecked = false;

  bool _check() {
    setState(() => _isChecked = true);
    return _name.text.trim().isNotEmpty && _device.text.trim().isNotEmpty;
  }

  void _create(String password) => attempt(() async {
    final onDone = widget.onDone;
    final id = await create(name: _name.text.trim(), deviceName: _device.text.trim(), password: password);
    onDone(id, password);
  });

  @override
  void dispose() {
    _name.dispose();
    _device.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    Widget field(TextEditingController field, String label, String missing) => TextField(
      controller: field,
      maxLength: 100,
      decoration: InputDecoration(
        labelText: label,
        counterText: '',
        errorText: _isChecked && field.text.trim().isEmpty ? missing : null,
      ),
      onChanged: (_) => setState(() {}),
    );
    return FormPage(
      title: t('start.title', {'kind': widget.isFirst ? 'first' : 'other'}),
      step: t('start.step', {'number': 1}),
      onBack: isBusy ? null : widget.onBack,
      children: [
        if (!widget.isFirst) Text(t('start.otherPassword')),
        field(_name, t('start.vaultName'), t('start.needsName')),
        field(_device, t('common.deviceName'), t('common.giveDeviceName')),
        NewPassword(
          button: t('start.createVault'),
          isBusy: isBusy,
          check: _check,
          onSubmitted: _create,
          problem: problem,
          problemTitle: t('start.notCreated'),
        ),
      ],
    );
  }
}
