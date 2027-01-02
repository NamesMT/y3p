import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../app/follow.dart';
import '../../app/shell.dart';
import '../../platform/biometrics.dart';
import '../../rust/dart.dart';
import '../../rust/dart/keys.dart';
import '../../ui/parts.dart';
import '../../ui/texts.dart';

/// All vaults of this device.
class ManageVaults extends StatefulWidget {
  const ManageVaults({super.key});

  @override
  State<ManageVaults> createState() => _ManageVaultsState();
}

class _ManageVaultsState extends State<ManageVaults> with Follow {
  int _removed = 0;

  @override
  Future<void> read() async {
    final all = await vaults();
    if (mounted) setState(() => _removed = all.where((vault) => vault.removedMs != null).length);
  }

  void _open(Widget page) => unawaited(Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => page)));

  Future<void> _rename(VaultState vault) => showDialog<void>(
    context: context,
    useRootNavigator: false,
    builder: (_) => _Rename(vault: vault),
  );

  @override
  Widget build(BuildContext context) {
    final shell = Shell.of(context);
    void leave() => Navigator.of(context).pop();
    return FormPage(
      title: t('vaults.manage'),
      onBack: leave,
      children: [
        for (final vault in shell.vaults)
          ListTile(
            contentPadding: EdgeInsets.zero,
            title: Text(nameOf(vault)),
            subtitle: Text(vault.isOpen ? t('vaults.state', {'state': 'open'}) : t('vaults.lockedAbout')),
            onTap: () {
              Navigator.of(context).pop();
              shell.choose(vault.id);
            },
            trailing: Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                if (vault.isOpen)
                  IconButton(
                    onPressed: () => _rename(vault),
                    icon: const Icon(Icons.edit_outlined),
                    tooltip: t('vaults.renameOne', {'vault': nameOf(vault)}),
                  ),
                IconButton(
                  onPressed: () => _open(RemoveVault(vault: vault)),
                  icon: const Icon(Icons.delete_outline),
                  tooltip: t('common.removeVault', {'vault': nameOf(vault)}),
                ),
              ],
            ),
          ),
        FilledButton(onPressed: shell.addVault, child: Text(t('native.oneMore'))),
        if (_removed > 0)
          TextButton(
            onPressed: () => _open(RemovedVaults(onBack: leave)),
            child: Text(t('vaults.stillHere', {'number': _removed})),
          ),
      ],
    );
  }
}

class _Rename extends StatefulWidget {
  const _Rename({required this.vault});

  final VaultState vault;

  @override
  State<_Rename> createState() => _RenameState();
}

class _RenameState extends State<_Rename> with Try {
  late final _name = TextEditingController(text: nameOf(widget.vault));

  Future<void> _save() => attempt(() async {
    final navigator = Navigator.of(context);
    await renameVault(vault: widget.vault.id, name: _name.text.trim());
    navigator.pop();
  });

  @override
  void dispose() {
    _name.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => AlertDialog(
    title: Text(t('vaults.renameOne', {'vault': nameOf(widget.vault)})),
    content: Column(
      mainAxisSize: MainAxisSize.min,
      spacing: 12,
      children: [
        TextField(
          controller: _name,
          autofocus: true,
          maxLength: 100,
          decoration: InputDecoration(
            labelText: t('start.vaultName'),
            counterText: '',
            errorText: _name.text.trim().isEmpty ? t('vault.typeName') : null,
          ),
          onChanged: (_) => setState(() {}),
        ),
        if (problem case final problem?) ProblemText(problem, title: t('vault.nameNotSaved')),
      ],
    ),
    actions: [
      TextButton(onPressed: () => Navigator.of(context).pop(), child: Text(t('common.cancel'))),
      TextButton(onPressed: _name.text.trim().isEmpty || isBusy ? null : _save, child: Text(t('common.rename'))),
    ],
  );
}

/// Why the last backup may not bring a vault back once it is deleted. Nothing if the file and its kit can.
(String, String)? doubtOf(LastBackup? backup) => switch (backup) {
  null => (t('vaults.noBackup'), t('vaults.noBackupAbout')),
  LastBackup(kit: null) => (t('vaults.noKit'), t('vaults.noKitAbout')),
  LastBackup(hasKit: false, :final kit?) => (t('vaults.kitNotSaved'), t('vaults.kitNotSavedAbout', {'id': kit})),
  LastBackup(isWhole: false, :final kit?) => (t('vaults.mayBeDamaged'), t('vaults.mayBeDamagedAbout', {'id': kit})),
  _ => null,
};

/// Also for a locked vault, whose password may be forgotten.
class RemoveVault extends StatefulWidget {
  const RemoveVault({super.key, required this.vault});

  final VaultState vault;

  @override
  State<RemoveVault> createState() => _RemoveVaultState();
}

class _RemoveVaultState extends State<RemoveVault> with Try {
  final _typed = TextEditingController();
  bool _isWrong = false;

  Future<void> _remove() async {
    String plain(String text) => text.replaceAll(RegExp(r'\s+'), ' ').trim();
    setState(() => _isWrong = plain(_typed.text) != plain(nameOf(widget.vault)));
    if (_isWrong) return;
    await attempt(() async {
      final navigator = Navigator.of(context);
      await removeVault(vault: widget.vault.id);
      // If it was the one on the screen, all its pages are gone already.
      if (mounted) navigator.pop();
    });
  }

  @override
  void dispose() {
    _typed.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final VaultState(:backup, :savedMs) = widget.vault;
    final vault = nameOf(widget.vault);
    final doubt = doubtOf(backup);
    return FormPage(
      title: t('vaults.removeTitle', {'vault': isolated(vault)}),
      onBack: isBusy ? null : () => Navigator.of(context).pop(),
      children: [
        Text(t('native.removeAbout', {'vault': isolated(vault)})),
        Text(t('vaults.lastChangeAt', {'date': momentText(savedMs)})),
        if (backup != null) Text(t('vaults.lastBackupAt', {'date': dateText(backup.writtenMs)})),
        if (doubt case (final title, final text)) Warning(title: title, text: text),
        TextField(
          controller: _typed,
          autocorrect: false,
          decoration: InputDecoration(
            labelText: t('vaults.typeName', {'vault': vault}),
            errorText: _isWrong ? t('vaults.typeExactly', {'vault': vault}) : null,
            errorMaxLines: 3,
          ),
          onChanged: (_) => setState(() => _isWrong = false),
          onSubmitted: (_) => _remove(),
        ),
        if (problem case final problem?) ProblemText(problem, title: t('vaults.notRemoved')),
        BusyButton(text: t('vaults.move'), isBusy: isBusy, onPressed: _remove),
        TextButton(onPressed: isBusy ? null : () => Navigator.of(context).pop(), child: Text(t('vaults.keep'))),
      ],
    );
  }
}

/// Still on this device, until the user deletes them.
class RemovedVaults extends StatefulWidget {
  const RemovedVaults({super.key, required this.onBack});

  final VoidCallback onBack;

  @override
  State<RemovedVaults> createState() => _RemovedVaultsState();
}

class _RemovedVaultsState extends State<RemovedVaults> with Follow, Try {
  List<VaultState>? _all;

  @override
  Future<void> read() async {
    final all = await vaults();
    if (mounted) setState(() => _all = all.where((vault) => vault.removedMs != null).toList());
  }

  Future<void> _erase(VaultState vault) async {
    final biometrics = Shell.capabilitiesOf(context).biometrics;
    final VaultState(:savedMs, :backup) = vault;
    final isSure = await ask(
      context,
      title: t('vaults.deleteTitle', {'vault': isolated(nameOf(vault))}),
      text: sentences([
        t('vaults.deleteAbout'),
        t('vaults.lastChangeAt', {'date': momentText(savedMs)}),
        if (backup != null) t('vaults.lastBackupAt', {'date': dateText(backup.writtenMs)}),
        doubtOf(backup)?.$2 ?? t('vaults.onlyBackup', {'id': backup!.kit!}),
      ]),
      yes: t('vaults.delete'),
      no: t('vaults.keepIt'),
    );
    if (!isSure) return;
    await attempt(() async {
      await eraseVault(vault: vault.id);
      if (biometrics) await forgetFinger(vault.id);
    });
  }

  @override
  Widget build(BuildContext context) {
    final all = _all;
    if (all == null) return const Scaffold();
    return FormPage(
      title: t('vaults.removedTitle'),
      onBack: widget.onBack,
      children: [
        Text(all.isEmpty ? t('vaults.noneRemoved') : t('vaults.removedAbout')),
        for (final vault in all)
          ListTile(
            contentPadding: EdgeInsets.zero,
            title: Text(nameOf(vault)),
            subtitle: Text(
              '${t('vaults.removedOn', {'date': dateText(vault.removedMs!)})} · '
              '${t('vaults.changedOn', {'date': dateText(vault.savedMs)})}',
            ),
            trailing: Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                IconButton(
                  onPressed: isBusy ? null : () => attempt(() => putBackVault(vault: vault.id)),
                  icon: const Icon(Icons.restore),
                  tooltip: t('vaults.putBackOne', {'vault': nameOf(vault)}),
                ),
                IconButton(
                  onPressed: isBusy ? null : () => _erase(vault),
                  icon: const Icon(Icons.delete_forever_outlined),
                  tooltip: t('vaults.deleteOne', {'vault': nameOf(vault)}),
                ),
              ],
            ),
          ),
        if (problem case final problem?) ProblemText(problem, title: t('vaults.notChanged')),
      ],
    );
  }
}
