import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../app/follow.dart';
import '../../app/shell.dart';
import '../../rust/dart/entries.dart' hide EntryForm;
import '../../rust/dart/fresh.dart';
import '../../rust/dart/sync.dart';
import '../../rust/problem.dart';
import '../../ui/parts.dart';
import '../../ui/texts.dart';
import '../entries/entry.dart';
import '../sync/sync.dart';
import '../sync/sync_devices.dart';
import '../sync/sync_move.dart';
import '../sync/sync_setup.dart';
import '../sync/sync_texts.dart';
import '../vault/password.dart';
import '../vault/unlock.dart';
import '../vault/vaults.dart';
import 'backup.dart';
import 'kit.dart';

enum _CopyStep { form, done, kit }

/// Copies all entries from [fromVault] into a brand-new vault with fresh encryption keys.
class CopyToFreshPage extends StatefulWidget {
  const CopyToFreshPage({super.key, required this.fromVault});

  final String fromVault;

  @override
  State<CopyToFreshPage> createState() => _CopyToFreshPageState();
}

class _CopyToFreshPageState extends State<CopyToFreshPage> with Try, Wait {
  _CopyStep _step = _CopyStep.form;
  TextEditingController? _name;
  TextEditingController? _device;
  final _oldPassword = TextEditingController();
  int _entries = 0;
  int _drafts = 0;
  bool _needsOldPassword = false;
  bool _missingName = false;
  bool _missingDevice = false;
  bool _missingOld = false;
  bool _loaded = false;
  CopyFreshResult? _result;
  String? _newPassword;

  @override
  void initState() {
    super.initState();
    unawaited(_load());
  }

  Future<void> _load() async {
    try {
      final list = await entries(vault: widget.fromVault);
      final draftList = await drafts(vault: widget.fromVault);
      if (!mounted) return;
      final needsOld = list.any((entry) => entry.isLocked);
      setState(() {
        _entries = list.where((entry) => !entry.inTrash).length;
        _drafts = draftList.length;
        _needsOldPassword = needsOld;
        _loaded = true;
      });
      if (needsOld) unawaited(lookAtWait(widget.fromVault));
    } catch (_) {
      // Locked meanwhile.
    }
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (_name == null) {
      final vaultState = Shell.of(context).vault(widget.fromVault);
      final oldName = vaultState == null ? '' : nameOf(vaultState);
      _name = TextEditingController(text: oldName.isEmpty ? '' : '$oldName 2');
    }
    _device ??= TextEditingController(text: Shell.of(context).deviceName);
  }

  bool _check() {
    final nameEmpty = _name!.text.trim().isEmpty;
    final deviceEmpty = _device!.text.trim().isEmpty;
    final oldEmpty = _needsOldPassword && _oldPassword.text.isEmpty;
    setState(() {
      _missingName = nameEmpty;
      _missingDevice = deviceEmpty;
      _missingOld = oldEmpty;
    });
    return !nameEmpty && !deviceEmpty && !oldEmpty;
  }

  void _create(String password) => attempt(() async {
    if (wait > 0) return;
    try {
      final result = await copyToFreshVault(
        fromVault: widget.fromVault,
        name: _name!.text.trim(),
        deviceName: _device!.text.trim(),
        oldPassword: _needsOldPassword ? _oldPassword.text : null,
        newPassword: password,
      );
      _oldPassword.clear();
      if (!mounted) return;
      setState(() {
        _result = result;
        _newPassword = password;
        _step = _CopyStep.done;
      });
    } on Problem catch (error) {
      if (error == Problem.locked && mounted) {
        setState(() => _needsOldPassword = true);
        unawaited(lookAtWait(widget.fromVault));
        return;
      }
      if (mounted) unawaited(lookAtWait(widget.fromVault));
      rethrow;
    }
  });

  void _openNew() {
    final result = _result;
    if (result == null) return;
    _newPassword = null;
    Shell.of(context).choose(result.newVault);
  }

  @override
  void dispose() {
    _name?.dispose();
    _device?.dispose();
    _oldPassword.dispose();
    _newPassword = null;
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final vaultState = Shell.of(context).vault(widget.fromVault);
    if (vaultState == null) return const Scaffold();
    final oldName = isolated(nameOf(vaultState));
    final result = _result;
    if (_step == _CopyStep.kit && result != null && _newPassword != null) {
      return KitSteps(vault: result.newVault, password: _newPassword, onDone: _openNew);
    }
    if (_step == _CopyStep.done && result != null) {
      final newName = isolated(_name!.text.trim());
      return FormPage(
        title: result.refused == 0 ? t('keys.allCopied') : t('keys.notAllCopied'),
        step: newName,
        onBack: _openNew,
        children: [
          Text(t('keys.copiedFromVault', {'name': newName, 'number': result.copied, 'vault': oldName})),
          if (result.refused > 0)
            Warning(
              title: t('keys.refused', {'number': result.refused}),
              text: t('keys.refusedInVault', {'number': result.refused, 'vault': oldName}),
            ),
          if (result.conflicts > 0)
            Warning(isQuiet: true, title: t('versions.conflict'), text: t('keys.conflictsAbout', {'name': newName})),
          Text(t('keys.needsKit', {'name': newName})),
          FilledButton(onPressed: () => setState(() => _step = _CopyStep.kit), child: Text(t('common.saveKit'))),
          TextButton(onPressed: _openNew, child: Text(t('common.notNow'))),
        ],
      );
    }
    return FormPage(
      title: t('keys.copyAll'),
      step: oldName,
      onBack: isBusy ? null : () => Navigator.of(context).pop(),
      children: [
        if (!_loaded)
          const Center(child: CircularProgressIndicator())
        else ...[
          Text(t('keys.copyAbout', {'vault': oldName, 'number': _entries})),
          if (_drafts > 0)
            Warning(
              title: t('keys.formsStay', {'number': _drafts}),
              text: t('keys.formsStayAbout', {'number': _drafts, 'vault': oldName}),
            ),
          TextField(
            controller: _name,
            maxLength: 100,
            enableIMEPersonalizedLearning: false,
            decoration: InputDecoration(
              labelText: t('start.vaultName'),
              counterText: '',
              errorText: _missingName ? t('start.needsName') : null,
            ),
            onChanged: (_) => setState(() => _missingName = false),
          ),
          TextField(
            controller: _device,
            maxLength: 100,
            enableIMEPersonalizedLearning: false,
            decoration: InputDecoration(
              labelText: t('common.deviceName'),
              counterText: '',
              errorText: _missingDevice ? t('common.giveDeviceName') : null,
            ),
            onChanged: (_) => setState(() => _missingDevice = false),
          ),
          if (_needsOldPassword)
            PasswordField(
              controller: _oldPassword,
              label: t('locked.passwordOf', {'vault': oldName}),
              error: _missingOld
                  ? t('common.typePassword')
                  : problem == Problem.wrongCredential
                  ? t('lock.wrong')
                  : null,
              onChanged: () => setState(() {
                _missingOld = false;
                if (problem == Problem.wrongCredential) problem = null;
              }),
            ),
          NewPassword(
            button: wait > 0 ? t('lock.wait', {'number': wait}) : t('keys.createAndCopy'),
            isBusy: isBusy || wait > 0,
            check: _check,
            onSubmitted: _create,
            problem: problem == Problem.wrongCredential || problem == Problem.tooSoon ? null : problem,
            problemTitle: t('start.notCreated'),
          ),
        ],
      ],
    );
  }
}

/// Guided steps after copying a compromised vault into a fresh vault with new keys.
class FreshGuidePage extends StatefulWidget {
  const FreshGuidePage({super.key, required this.vault});

  final String vault;

  @override
  State<FreshGuidePage> createState() => _FreshGuidePageState();
}

class _FreshGuidePageState extends State<FreshGuidePage> with Follow, Try {
  FreshGuideView? _guide;
  String _oldAddress = '';
  bool _loaded = false;
  bool _popped = false;

  @override
  Future<void> read() async {
    try {
      final guide = await freshGuide(vault: widget.vault);
      String oldAddress = '';
      if (guide != null && guide.fromIsOpen && guide.fromStorage != null) {
        final oldSync = await syncView(vault: guide.fromVault);
        oldAddress = oldSync?.address ?? '';
      }
      if (!mounted) return;
      if (guide == null && !_popped) {
        _popped = true;
        Navigator.of(context).pop();
        return;
      }
      setState(() {
        _guide = guide;
        _oldAddress = oldAddress;
        _loaded = true;
      });
    } catch (_) {
      // Locked meanwhile.
    }
  }

  Future<void> _open(Widget page) async {
    await Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => page));
    await refresh();
  }

  Future<void> _hide() => attempt(() async {
    await endFresh(vault: widget.vault);
    if (mounted && !_popped) {
      _popped = true;
      Navigator.of(context).pop();
    }
  });

  Widget _step(BuildContext context, int number, String title, List<Widget> children, {String? state}) => Container(
    padding: const EdgeInsets.only(bottom: 16),
    decoration: BoxDecoration(
      border: Border(bottom: BorderSide(color: Theme.of(context).colorScheme.outlineVariant)),
    ),
    child: Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: 8,
      children: [
        Row(
          spacing: 8,
          children: [
            Expanded(child: Text('$number. $title', style: Theme.of(context).textTheme.titleMedium)),
            if (state case final state?)
              Text(state, style: TextStyle(color: Theme.of(context).colorScheme.onSurfaceVariant)),
          ],
        ),
        ...children,
      ],
    ),
  );

  @override
  Widget build(BuildContext context) {
    final shell = Shell.of(context);
    final vaultState = shell.vault(widget.vault);
    if (vaultState == null) return const Scaffold();
    final vaultName = isolated(nameOf(vaultState));
    void leave() => Navigator.of(context).pop();
    final guide = _guide;
    if (!_loaded || guide == null) {
      return FormPage(
        title: t('keys.leftToDo'),
        step: vaultName,
        onBack: leave,
        children: const [Center(child: CircularProgressIndicator())],
      );
    }
    final oldName = isolated(guide.fromName ?? t('vault.label'));
    final oldStorage = guide.fromStorage;
    final hasOldStorage = !guide.fromIsRemoved && oldStorage != null;
    final cloud = oldStorage != null ? cloudOf(oldStorage) : null;
    final backupOk = guide.newHasKit && guide.newIsBackedUp;
    final beforeStopping = !backupOk
        ? t(guide.newIsSynced ? 'fresh.needBackup' : 'fresh.needBoth', {'vault': vaultName})
        : guide.newIsSynced
        ? ''
        : t('fresh.needSync', {'vault': vaultName});
    final oldVaultState = shell.vault(guide.fromVault);

    var stepNumber = 0;
    final steps = <Widget>[];
    if (hasOldStorage) {
      stepNumber++;
      steps.add(
        _step(context, stepNumber, t('fresh.lockOut'), [
          if (cloud != null)
            Text(t('fresh.cloud', {'cloud': cloud.name, 'owner': cloud.owner}))
          else ...[
            Text(oldStorage == SyncStorageKind.server ? t('fresh.server', {'old': oldName}) : t('fresh.s3')),
            if (!guide.fromIsOpen)
              OutlinedButton(
                onPressed: () => shell.choose(guide.fromVault),
                child: Text(t('fresh.unlock', {'old': oldName})),
              )
            else if (oldStorage == SyncStorageKind.server)
              OutlinedButton(
                onPressed: () => _open(DevicesPage(vault: guide.fromVault, kind: SyncStorageKind.server)),
                child: Text(t('fresh.devices', {'old': oldName})),
              )
            else
              OutlinedButton(
                onPressed: () =>
                    _open(MoveSyncPage(vault: guide.fromVault, kind: SyncStorageKind.s3, address: _oldAddress)),
                child: Text(t('fresh.key')),
              ),
          ],
        ]),
      );
    }

    stepNumber++;
    steps.add(
      _step(context, stepNumber, t('fresh.backup'), [
        if (backupOk)
          Text(t('fresh.saved'))
        else if (!guide.newHasKit) ...[
          Text(t('fresh.kit', {'vault': vaultName})),
          FilledButton(
            onPressed: () {
              final navigator = Navigator.of(context);
              unawaited(
                navigator
                    .push(
                      MaterialPageRoute<void>(
                        builder: (_) => KitSteps(vault: widget.vault, onDone: navigator.pop),
                      ),
                    )
                    .then((_) => refresh()),
              );
            },
            child: Text(t('common.saveKit')),
          ),
        ] else ...[
          Text(t('fresh.file')),
          FilledButton(
            onPressed: () => _open(BackupPage(vault: widget.vault)),
            child: Text(t('common.exportBackup')),
          ),
        ],
      ]),
    );

    if (hasOldStorage || guide.newIsSynced) {
      stepNumber++;
      steps.add(
        _step(context, stepNumber, t('fresh.sync', {'vault': vaultName}), [
          if (!guide.newIsSynced) ...[
            Text(t('fresh.off')),
            OutlinedButton(
              onPressed: () => _open(SyncSetupPage(vault: widget.vault)),
              child: Text(t('sync.setUp')),
            ),
          ] else
            Text(t('sync.synced')),
        ]),
      );
    }

    if (guide.newIsSynced) {
      stepNumber++;
      steps.add(
        _step(context, stepNumber, t('syncSetup.bringOthers'), [
          Text(t('fresh.join')),
          OutlinedButton(
            onPressed: () => unawaited(
              syncView(vault: widget.vault).then((view) {
                if (mounted && view != null) {
                  unawaited(_open(AddDevicePage(vault: widget.vault, kind: view.kind)));
                }
              }),
            ),
            child: Text(t('sync.add')),
          ),
        ], state: guide.newOtherDevices ? t('fresh.elsewhere') : t('fresh.here')),
      );
    }

    stepNumber++;
    steps.add(
      _step(context, stepNumber, t('fresh.websites'), [
        Text(t('fresh.change')),
        guide.doneCount == guide.totalCount
            ? OutlinedButton(
                onPressed: () => _open(FreshChecklistPage(vault: widget.vault)),
                child: Text(t('fresh.list')),
              )
            : FilledButton(
                onPressed: () => _open(FreshChecklistPage(vault: widget.vault)),
                child: Text(t('fresh.list')),
              ),
      ], state: t('fresh.count', {'done': guide.doneCount, 'all': guide.totalCount})),
    );

    if (hasOldStorage) {
      stepNumber++;
      steps.add(
        _step(context, stepNumber, t('fresh.end', {'old': oldName}), [
          Text(t('fresh.offline')),
          if (beforeStopping.isNotEmpty)
            Text(beforeStopping, style: const TextStyle(fontWeight: FontWeight.w600))
          else if (!guide.fromIsOpen)
            OutlinedButton(
              onPressed: () => shell.choose(guide.fromVault),
              child: Text(t('fresh.unlock', {'old': oldName})),
            )
          else
            OutlinedButton(
              onPressed: () => _open(StopSyncPage(vault: guide.fromVault, kind: oldStorage)),
              child: Text(t('syncSetup.stopAndDelete')),
            ),
        ]),
      );
    }

    if (!guide.fromIsRemoved) {
      stepNumber++;
      steps.add(
        _step(context, stepNumber, t('fresh.remove', {'old': oldName}), [
          if (guide.refused > 0)
            Warning(
              title: t('keys.refused', {'number': guide.refused}),
              text: t('keys.refusedInVault', {'number': guide.refused, 'vault': oldName}),
            ),
          if (oldStorage != null)
            Text(t('fresh.stopFirst'))
          else if (!guide.fromIsOpen) ...[
            Text(t('fresh.unchecked', {'old': oldName})),
            OutlinedButton(
              onPressed: () => shell.choose(guide.fromVault),
              child: Text(t('fresh.unlock', {'old': oldName})),
            ),
          ] else if (!backupOk)
            Text(t('fresh.needBackup', {'vault': vaultName}))
          else ...[
            Text(t('fresh.putBack')),
            if (oldVaultState != null)
              OutlinedButton(
                onPressed: () => _open(RemoveVault(vault: oldVaultState)),
                child: Text(t('common.removeVault', {'vault': oldName})),
              ),
          ],
        ]),
      );
    }

    return FormPage(
      title: t('keys.leftToDo'),
      step: vaultName,
      onBack: leave,
      children: [
        Warning(title: t('fresh.copies'), text: t('fresh.most')),
        if (problem case final problem?) ProblemText(problem, title: t('fresh.problem')),
        ...steps,
        Hint(t('fresh.local')),
        OutlinedButton(onPressed: leave, child: Text(t('common.close'))),
        TextButton(onPressed: isBusy ? null : _hide, child: Text(t('fresh.hide'))),
      ],
    );
  }
}

/// Checklist of website credentials to rotate after moving to a fresh vault.
class FreshChecklistPage extends StatefulWidget {
  const FreshChecklistPage({super.key, required this.vault});

  final String vault;

  @override
  State<FreshChecklistPage> createState() => _FreshChecklistPageState();
}

class _FreshChecklistPageState extends State<FreshChecklistPage> with Follow, Try {
  final _search = TextEditingController();
  FreshGuideView? _guide;
  Set<String>? _initialDone;
  bool _loaded = false;

  @override
  void initState() {
    super.initState();
    _search.addListener(() {
      if (mounted) setState(() {});
    });
  }

  @override
  Future<void> read() async {
    try {
      final guide = await freshGuide(vault: widget.vault);
      if (!mounted) return;
      setState(() {
        _guide = guide;
        _initialDone ??= {
          for (final entry in guide?.entries ?? const <FreshEntry>[])
            if (entry.isDone) entry.id,
        };
        _loaded = true;
      });
    } catch (_) {
      // Locked meanwhile.
    }
  }

  Future<void> _toggle(String entry, bool isDone) => attempt(() async {
    await tickFresh(vault: widget.vault, entry: entry, isDone: isDone);
    await refresh();
  });

  @override
  void dispose() {
    _search.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final vaultState = Shell.of(context).vault(widget.vault);
    final vaultName = vaultState == null ? '' : isolated(nameOf(vaultState));
    void leave() => Navigator.of(context).pop();
    final guide = _guide;
    if (!_loaded || guide == null) {
      return FormPage(
        title: t('fresh.websites'),
        step: vaultName.isEmpty ? null : vaultName,
        onBack: leave,
        children: const [Center(child: CircularProgressIndicator())],
      );
    }
    final initialDone = _initialDone ?? const <String>{};
    final query = _search.text.trim().toLowerCase();
    final ordered = [...guide.entries]
      ..sort((a, b) {
        final doneDiff = (initialDone.contains(a.id) ? 1 : 0) - (initialDone.contains(b.id) ? 1 : 0);
        if (doneDiff != 0) return doneDiff;
        return a.name.toLowerCase().compareTo(b.name.toLowerCase());
      });
    final shown = query.isEmpty
        ? ordered
        : [
            for (final item in ordered)
              if (item.name.toLowerCase().contains(query) || (item.account?.toLowerCase().contains(query) ?? false))
                item,
          ];
    return FormPage(
      title: t('fresh.websites'),
      step: vaultName.isEmpty ? null : vaultName,
      onBack: leave,
      children: [
        Text(guide.entries.isEmpty ? t('fresh.empty') : t('fresh.how')),
        Text(
          t('fresh.count', {'done': guide.doneCount, 'all': guide.totalCount}),
          style: const TextStyle(fontWeight: FontWeight.w600),
        ),
        if (problem case final problem?) ProblemText(problem, title: t('fresh.problem')),
        if (guide.entries.length > 10)
          TextField(
            controller: _search,
            enableIMEPersonalizedLearning: false,
            textInputAction: TextInputAction.search,
            decoration: InputDecoration(labelText: t('fresh.search'), prefixIcon: const Icon(Icons.search)),
          ),
        if (guide.entries.isNotEmpty && shown.isEmpty) Text(t('fresh.noMatch')),
        for (final item in shown)
          Container(
            padding: const EdgeInsets.only(bottom: 8),
            decoration: BoxDecoration(
              border: Border(bottom: BorderSide(color: Theme.of(context).colorScheme.outlineVariant)),
            ),
            child: Row(
              children: [
                Expanded(
                  child: CheckboxListTile(
                    contentPadding: EdgeInsets.zero,
                    controlAffinity: ListTileControlAffinity.leading,
                    value: item.isDone,
                    onChanged: isBusy ? null : (checked) => _toggle(item.id, checked ?? false),
                    title: Text(item.name.isEmpty ? t('entry.noName') : item.name),
                    subtitle: switch ((item.hasPasskey, item.hasRecoveryCodes)) {
                      (true, true) => Text('${t('sitePasskeys.inEntry')}\n${t('fresh.newCodes')}'),
                      (true, false) => Text(t('sitePasskeys.inEntry')),
                      (false, true) => Text(t('fresh.newCodes')),
                      (false, false) => item.account != null && item.account!.isNotEmpty ? Text(item.account!) : null,
                    },
                  ),
                ),
                TextButton(
                  onPressed: () => Navigator.of(context).push(
                    MaterialPageRoute<void>(
                      builder: (_) => EntryPage(vault: widget.vault, entry: item.id, readOnly: false),
                    ),
                  ),
                  child: Text(t('import.open')),
                ),
              ],
            ),
          ),
      ],
    );
  }
}
