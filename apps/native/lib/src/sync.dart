import 'dart:async';

import 'package:material_ui/material_ui.dart';

import 'backup.dart';
import 'follow.dart';
import 'parts.dart';
import 'rust/dart.dart';
import 'rust/dart/sync.dart';
import 'rust/problem.dart';
import 'seconds.dart';
import 'shell.dart';
import 'sync_devices.dart';
import 'sync_move.dart';
import 'sync_parts.dart';
import 'sync_setup.dart';
import 'sync_texts.dart';
import 'texts.dart';
import 'vaults.dart';

/// Where a vault is synced, its current status, notices, and sync controls.
class SyncPage extends StatefulWidget {
  const SyncPage({super.key, required this.vault, this.readOnly = false});

  final String vault;
  final bool readOnly;

  @override
  State<SyncPage> createState() => _SyncPageState();
}

class _SyncPageState extends State<SyncPage> with Follow, Try {
  SyncView? _view;
  Safety? _safety;
  bool _loaded = false;
  bool _leaveOldSure = false;
  String? _message;
  Timer? _clock;

  @override
  void initState() {
    super.initState();
    _clock = Timer.periodic(const Duration(minutes: 1), (_) {
      if (mounted && _view != null) setState(() {});
    });
  }

  @override
  Future<void> read() async {
    try {
      final view = await syncView(vault: widget.vault);
      final nowSafety = widget.readOnly ? null : await safety(vault: widget.vault);
      if (!mounted) return;
      setState(() {
        _view = view;
        _safety = nowSafety;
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

  Future<void> _syncNow() => attempt(() async {
    setState(() => _message = null);
    final outcome = await syncNow(vault: widget.vault);
    if (!mounted) return;
    if (outcome.kind == SyncOutcomeKind.ask) {
      await _open(SyncQuestionPage(vault: widget.vault));
    }
    await refresh();
  });

  Future<void> _giveUp() async {
    final vaultState = Shell.of(context).vault(widget.vault);
    if (vaultState == null) return;
    final sure = await ask(
      context,
      title: t('native.syncGiveUp'),
      text: t('syncSetup.stopAbout', {'vault': isolated(nameOf(vaultState))}),
      yes: t('native.syncGiveUp'),
      no: t('common.cancel'),
    );
    if (!sure) return;
    await attempt(() => giveUpConnect(vault: widget.vault));
    await refresh();
  }

  Future<void> _dismiss(SyncNoteKind kind) => attempt(() async {
    await dismissSyncNote(vault: widget.vault, kind: kind);
    await refresh();
  });

  Future<void> _trust(List<String> ids) => attempt(() async {
    setState(() => _message = null);
    final outcome = await trustRemovedDevices(vault: widget.vault, devices: ids);
    if (!mounted) return;
    if (outcome.kind == SyncOutcomeKind.ask) {
      await _open(SyncQuestionPage(vault: widget.vault));
    } else if (outcome.kind == SyncOutcomeKind.synced) {
      setState(() => _message = t('sync.tookOver'));
    }
    await refresh();
  });

  Future<void> _leaveOld(bool deleteFiles) => attempt(() async {
    setState(() => _message = null);
    final result = await leaveOldStorage(
      vault: widget.vault,
      deleteFiles: deleteFiles,
      isSure: !deleteFiles && _leaveOldSure,
    );
    if (!mounted) return;
    switch (result.kind) {
      case SyncLeaveOldKind.left:
        _leaveOldSure = false;
        final left = result.filesLeft;
        _message = deleteFiles
            ? (left != null && left > 0 ? t('syncSetup.oldDeletedExcept', {'number': left}) : t('syncSetup.oldDeleted'))
            : t('syncSetup.oldLeft');
      case SyncLeaveOldKind.waiting:
        _message = t('syncSetup.oldWaiting');
      case SyncLeaveOldKind.unread:
        _leaveOldSure = true;
        _message = t('syncSetup.oldUnread');
      case SyncLeaveOldKind.notDone:
        final notDone = result.notDone;
        if (notDone?.kind == SyncOutcomeKind.ask) {
          await _open(SyncQuestionPage(vault: widget.vault));
        } else {
          _message = t('syncSetup.oldNotAll');
        }
    }
    await refresh();
  });

  Future<void> _rename(String current) async {
    final saved = await showDialog<bool>(
      context: context,
      useRootNavigator: false,
      builder: (_) => _RenameDeviceDialog(vault: widget.vault, initial: current),
    );
    if (saved == true) await refresh();
  }

  void _pauseAction(SyncPauseAction action, SyncView view) {
    final shell = Shell.of(context);
    switch (action) {
      case SyncPauseAction.review:
        unawaited(_open(SyncQuestionPage(vault: widget.vault)));
      case SyncPauseAction.join:
        shell.addVault();
      case SyncPauseAction.manage:
        unawaited(_open(const ManageVaults()));
      case SyncPauseAction.follow:
        unawaited(
          _open(
            MoveSyncPage(
              vault: widget.vault,
              kind: view.kind,
              address: view.address,
              isMoving: view.old != null,
              startsWithCode: true,
            ),
          ),
        );
      case SyncPauseAction.fix:
        unawaited(
          _open(MoveSyncPage(vault: widget.vault, kind: view.kind, address: view.address, isMoving: view.old != null)),
        );
    }
  }

  @override
  void dispose() {
    _clock?.cancel();
    super.dispose();
  }

  Widget _infoRow(
    BuildContext context, {
    required String label,
    required String value,
    String? detail,
    Widget? trailing,
  }) {
    final quiet = Theme.of(context).colorScheme.onSurfaceVariant;
    return Container(
      padding: const EdgeInsets.only(bottom: 12),
      decoration: BoxDecoration(
        border: Border(bottom: BorderSide(color: Theme.of(context).colorScheme.outlineVariant)),
      ),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.center,
        spacing: 12,
        children: [
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              spacing: 2,
              children: [
                Text(label, style: Theme.of(context).textTheme.bodySmall?.copyWith(color: quiet)),
                Text(value, style: const TextStyle(fontWeight: FontWeight.w500)),
                if (detail case final detail?)
                  Text(detail, style: Theme.of(context).textTheme.bodySmall?.copyWith(color: quiet)),
              ],
            ),
          ),
          ?trailing,
        ],
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final vaultState = Shell.of(context).vault(widget.vault);
    if (vaultState == null) return const Scaffold();
    final vaultName = isolated(nameOf(vaultState));
    void leave() => Navigator.of(context).pop();
    if (!_loaded) {
      return FormPage(
        title: t('settings.sync'),
        step: vaultName,
        onBack: leave,
        children: const [Center(child: CircularProgressIndicator())],
      );
    }
    final view = _view;
    if (view == null) {
      return FormPage(
        title: t('settings.sync'),
        step: vaultName,
        onBack: leave,
        children: [
          Text(t('sync.onlyHere', {'vault': vaultName})),
          if (widget.readOnly)
            Text(t('sync.readOnly'))
          else ...[
            FilledButton(
              onPressed: () => _open(SyncSetupPage(vault: widget.vault)),
              child: Text(t('sync.setUp')),
            ),
            OutlinedButton(
              onPressed: () => _open(ConnectAgainPage(vault: widget.vault)),
              child: Text(t('native.syncConnectAgain')),
            ),
            Hint(t('native.syncConnectAgainAbout')),
          ],
          if (problem case final problem?) ProblemText(problem),
        ],
      );
    }

    final nowMs = DateTime.now().millisecondsSinceEpoch;
    final line = syncLineText(view, _safety, nowMs);
    final pause = pauseText(view);
    final asksForAccess = _safety?.waitsFor != null || view.isWaitingForAccess;
    final canMove =
        view.state.kind != SyncLiveKind.pausedStopped ||
        !const [SyncStopped.removed, SyncStopped.freshKeys].contains(view.state.stopped);
    final failure = problem is Problem && view.state.kind != SyncLiveKind.synced
        ? failureText(problem! as Problem, view.kind)
        : null;
    final pauseButtonLabel = switch (pause?.action) {
      SyncPauseAction.review => t('sync.lookAtEntries'),
      SyncPauseAction.join => t('sync.joinAsNew'),
      SyncPauseAction.manage => t('vaults.manage'),
      SyncPauseAction.follow => t('sync.typeUpdateCode'),
      SyncPauseAction.fix => t('sync.changeAccess'),
      null => null,
    };

    return FormPage(
      title: t('settings.sync'),
      step: vaultName,
      onBack: isBusy ? null : leave,
      children: [
        if (view.isNew) ...[
          Warning(
            title: t('syncSetup.notConnectedTitle'),
            text: t('syncSetup.notConnected'),
            button: t('sync.now'),
            onPressed: isBusy ? null : _syncNow,
          ),
          OutlinedButton(onPressed: isBusy ? null : _giveUp, child: Text(t('native.syncGiveUp'))),
        ],
        if (asksForAccess)
          Warning(
            title: _safety?.waitsFor == Access.kit ? t('sync.confirmKit') : t('sync.confirmPassword'),
            text: t('sync.accessChanged'),
            button: t('common.continue'),
            onPressed: () => _open(BackupPage(vault: widget.vault)),
          ),
        if (pause != null)
          Warning(
            title: pause.title,
            text: pause.text,
            button: pauseButtonLabel ?? t('common.tryAgain'),
            onPressed: isBusy
                ? null
                : pause.action != null
                ? () => _pauseAction(pause.action!, view)
                : _syncNow,
            child: pause.action == SyncPauseAction.fix || pause.action == SyncPauseAction.manage
                ? Align(
                    alignment: Alignment.centerRight,
                    child: TextButton(onPressed: isBusy ? null : _syncNow, child: Text(t('common.tryAgain'))),
                  )
                : null,
          )
        else if (view.state.kind == SyncLiveKind.partly)
          Warning(
            title: t('sync.partly'),
            text: t('sync.partlyText', {
              'names': listText([for (final name in view.state.devices) name.isEmpty ? t('sync.unknownInList') : name]),
            }),
          ),
        if (view.hasQuestion && pause?.action != SyncPauseAction.review)
          Warning(
            title: t('sync.askTitle'),
            text: t('sync.ask'),
            button: t('sync.lookAtEntries'),
            onPressed: () => _open(SyncQuestionPage(vault: widget.vault)),
          ),
        for (final note in view.notes) ...[
          () {
            final shown = noteText(note);
            return Warning(
              title: shown.title,
              text: shown.text,
              isQuiet: note.kind == SyncNoteKind.back || note.kind == SyncNoteKind.lost,
              button: t('common.gotIt'),
              onPressed: isBusy ? null : () => _dismiss(note.kind),
              child: note.kind == SyncNoteKind.removedChanged
                  ? Align(
                      alignment: Alignment.centerRight,
                      child: TextButton(
                        onPressed: isBusy ? null : () => _trust(note.ids),
                        child: Text(t('sync.takeOver')),
                      ),
                    )
                  : null,
            );
          }(),
        ],
        if (view.old case final old? when !widget.readOnly)
          Warning(
            title: old.waitingNames.isNotEmpty ? t('sync.movingTitle') : t('sync.movedTitle'),
            text: old.waitingNames.isNotEmpty
                ? t('sync.moving', {
                    'vault': vaultName,
                    'old': whereText(old.kind, old.address),
                    'names': listText([
                      for (final name in old.waitingNames) name.isEmpty ? t('sync.unknownInList') : name,
                    ]),
                  })
                : t('sync.moved', {'vault': vaultName, 'old': whereText(old.kind, old.address)}),
            child: Wrap(
              spacing: 8,
              alignment: WrapAlignment.end,
              children: [
                if (old.waitingNames.isNotEmpty)
                  TextButton(
                    onPressed: isBusy ? null : () => _open(UpdateCodesPage(vault: widget.vault, kind: view.kind)),
                    child: Text(t('sync.updateCodes')),
                  )
                else ...[
                  TextButton(onPressed: isBusy ? null : () => _leaveOld(true), child: Text(t('sync.deleteOld'))),
                  TextButton(onPressed: isBusy ? null : () => _leaveOld(false), child: Text(t('sync.leaveOld'))),
                ],
              ],
            ),
          ),
        if (_message case final message?) Warning(title: message, isQuiet: true),
        if (failure case (:final title, :final text))
          ProblemText.text(text, title: title)
        else if (problem case final problem?)
          ProblemText(problem),
        _infoRow(context, label: storageLabel(view.kind), value: whereText(view.kind, view.address, view.account)),
        if (!widget.readOnly)
          _infoRow(
            context,
            label: t('sync.thisDevice'),
            value: view.thisDeviceName.isEmpty ? t('entry.noName') : view.thisDeviceName,
            trailing: TextButton(
              onPressed: isBusy ? null : () => _rename(view.thisDeviceName),
              child: Text(t('common.rename')),
            ),
          ),
        if (pause == null && !asksForAccess)
          _infoRow(
            context,
            label: t('sync.state'),
            value: syncLineText(
              SyncView(
                kind: view.kind,
                address: view.address,
                account: view.account,
                state: view.state,
                isNew: view.isNew,
                isWaitingForAccess: view.isWaitingForAccess,
                aheadMs: view.aheadMs,
                thisDeviceName: view.thisDeviceName,
                notes: view.notes,
                old: view.old,
                hasQuestion: view.hasQuestion,
              ),
              _safety,
              nowMs,
            ).text,
            detail: view.state.kind == SyncLiveKind.offline
                ? offlineText(view.state.offline ?? SyncOfflineReason.device, view.state.nextMs, view.kind, nowMs)
                : line.asks
                ? line.text
                : null,
            trailing: TextButton(onPressed: isBusy ? null : _syncNow, child: Text(t('sync.now'))),
          ),
        _infoRow(context, label: t('sync.last'), value: lastSyncText(view.syncedAtMs, nowMs)),
        if (pause == null && !widget.readOnly) ...[
          OutlinedButton(
            onPressed: isBusy ? null : () => _open(AddDevicePage(vault: widget.vault, kind: view.kind)),
            child: Text(t('sync.add')),
          ),
          OutlinedButton(
            onPressed: isBusy
                ? null
                : () => _open(DevicesPage(vault: widget.vault, kind: view.kind, oldKind: view.old?.kind)),
            child: Text(t('sync.devices')),
          ),
        ],
        if (canMove && !widget.readOnly)
          TextButton(
            onPressed: isBusy
                ? null
                : () => _open(
                    MoveSyncPage(
                      vault: widget.vault,
                      kind: view.kind,
                      address: view.address,
                      isMoving: view.old != null,
                    ),
                  ),
            child: Text(t('sync.move')),
          ),
        TextButton(
          onPressed: isBusy
              ? null
              : () => _open(
                  StopSyncPage(
                    vault: widget.vault,
                    kind: view.kind,
                    oldAddress: view.old == null ? null : whereText(view.old!.kind, view.old!.address),
                  ),
                ),
          child: Text(t('sync.stop')),
        ),
        Hint(t('sync.about')),
      ],
    );
  }
}

class _RenameDeviceDialog extends StatefulWidget {
  const _RenameDeviceDialog({required this.vault, required this.initial});

  final String vault;
  final String initial;

  @override
  State<_RenameDeviceDialog> createState() => _RenameDeviceDialogState();
}

class _RenameDeviceDialogState extends State<_RenameDeviceDialog> with Try {
  late final _name = TextEditingController(text: widget.initial);

  Future<void> _save() => attempt(() async {
    final navigator = Navigator.of(context);
    await renameThisDevice(vault: widget.vault, name: _name.text.trim());
    navigator.pop(true);
  });

  @override
  void dispose() {
    _name.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => AlertDialog(
    title: Text(t('sync.renameDevice')),
    content: Column(
      mainAxisSize: MainAxisSize.min,
      spacing: 12,
      children: [
        TextField(
          controller: _name,
          autofocus: true,
          maxLength: 100,
          enableIMEPersonalizedLearning: false,
          decoration: InputDecoration(
            labelText: t('common.deviceName'),
            counterText: '',
            errorText: _name.text.trim().isEmpty ? t('common.giveDeviceName') : null,
          ),
          onChanged: (_) => setState(() {}),
        ),
        if (problem case final problem?) ProblemText(problem),
      ],
    ),
    actions: [
      TextButton(onPressed: isBusy ? null : () => Navigator.of(context).pop(false), child: Text(t('common.cancel'))),
      TextButton(onPressed: _name.text.trim().isEmpty || isBusy ? null : _save, child: Text(t('common.rename'))),
    ],
  );
}

/// Asks before sync removes many entries that other devices removed.
class SyncQuestionPage extends StatefulWidget {
  const SyncQuestionPage({super.key, required this.vault});

  final String vault;

  @override
  State<SyncQuestionPage> createState() => _SyncQuestionPageState();
}

class _SyncQuestionPageState extends State<SyncQuestionPage> with Try {
  SyncQuestionView? _question;
  bool _loaded = false;
  final Set<String> _kept = {};

  @override
  void initState() {
    super.initState();
    unawaited(_load());
  }

  Future<void> _load() => attempt(() async {
    final question = await takeSyncQuestion(vault: widget.vault);
    if (!mounted) return;
    if (question == null) {
      Navigator.of(context).pop();
      return;
    }
    setState(() {
      _question = question;
      _kept.retainWhere((id) => question.entries.any((entry) => entry.id == id));
      _loaded = true;
    });
  });

  Future<void> _answer(bool keepAll) => attempt(() async {
    final question = _question;
    if (question == null) return;
    final answers = [
      for (final entry in question.entries)
        SyncEntryAnswer(id: entry.id, removalCode: entry.removalCode, keep: keepAll || _kept.contains(entry.id)),
    ];
    final outcome = await answerSyncQuestion(vault: widget.vault, answers: answers);
    if (!mounted) return;
    if (outcome.kind == SyncOutcomeKind.ask) {
      final next = await takeSyncQuestion(vault: widget.vault);
      if (!mounted) return;
      if (next == null) {
        Navigator.of(context).pop();
      } else {
        setState(() {
          _question = next;
          _kept.retainWhere((id) => next.entries.any((entry) => entry.id == id));
        });
      }
      return;
    }
    Navigator.of(context).pop();
  });

  @override
  Widget build(BuildContext context) {
    final vaultState = Shell.of(context).vault(widget.vault);
    final vaultName = vaultState == null ? '' : isolated(nameOf(vaultState));
    // "Decide later" pops WITHOUT calling cancelSyncQuestion so sync remains paused until answered.
    void later() => Navigator.of(context).pop();
    final question = _question;
    if (!_loaded || question == null) {
      return FormPage(
        title: t('sync.askTitle'),
        step: vaultName.isEmpty ? null : t('sync.context', {'vault': vaultName}),
        onBack: later,
        children: [
          if (problem case final problem?)
            ProblemText(problem, title: t('common.nothingChanged'))
          else
            const Center(child: CircularProgressIndicator()),
        ],
      );
    }
    final erased = question.entries.where((entry) => entry.isErased).length;
    final total = question.entries.length;
    final keptCount = _kept.length;
    return FormPage(
      title: t('sync.goingTitle', {'number': total}),
      step: vaultName.isEmpty ? null : t('sync.context', {'vault': vaultName}),
      onBack: isBusy ? null : later,
      children: [
        Text(t('sync.going', {'number': total})),
        if (question.tooLarge) Warning(title: t('sync.noRoomTitle'), text: t('sync.noRoom')),
        Text(
          erased == 0
              ? t('sync.allTrashed')
              : erased == total
              ? t('sync.allErased')
              : t('sync.someErased', {'number': erased}),
          style: erased > 0 ? TextStyle(color: Theme.of(context).colorScheme.error, fontWeight: FontWeight.w600) : null,
        ),
        for (final entry in question.entries)
          CheckboxListTile(
            contentPadding: EdgeInsets.zero,
            value: _kept.contains(entry.id),
            onChanged: isBusy
                ? null
                : (checked) => setState(() {
                    if (checked == true) {
                      _kept.add(entry.id);
                    } else {
                      _kept.remove(entry.id);
                    }
                  }),
            title: Text(entry.name.isEmpty ? t('entry.noName') : entry.name),
            subtitle: entry.isErased ? Text(t('sync.orErased')) : Text(t('sync.keep')),
          ),
        if (problem case final problem?) ProblemText(problem, title: t('common.nothingChanged')),
        if (keptCount < total) BusyButton(text: t('sync.keepAll'), isBusy: isBusy, onPressed: () => _answer(true)),
        BusyButton(
          text: keptCount == total
              ? t('sync.keepAll')
              : keptCount > 0
              ? t('sync.keepSome', {'number': keptCount})
              : t('sync.removeAll'),
          isBusy: isBusy,
          isMain: keptCount == total,
          onPressed: () => _answer(false),
        ),
        TextButton(onPressed: isBusy ? null : later, child: Text(t('sync.later'))),
      ],
    );
  }
}

/// Generates a pairing code and password so another device can join this vault.
class AddDevicePage extends StatefulWidget {
  const AddDevicePage({super.key, required this.vault, required this.kind});

  final String vault;
  final SyncStorageKind kind;

  @override
  State<AddDevicePage> createState() => _AddDevicePageState();
}

class _AddDevicePageState extends State<AddDevicePage> with Try {
  SyncCode? _code;
  bool _expired = false;
  ({String title, String text})? _outcomeError;

  @override
  void initState() {
    super.initState();
    seconds.addListener(_checkExpiry);
  }

  void _checkExpiry() {
    final ends = _code?.endsMs;
    if (ends != null && !_expired && formatCountdown(ends, DateTime.now().millisecondsSinceEpoch) == '') {
      if (mounted) setState(() => _expired = true);
    }
  }

  Future<void> _make(SyncAuth auth) => attempt(() async {
    setState(() {
      _outcomeError = null;
      _expired = false;
    });
    final result = await makePairingCode(vault: widget.vault, auth: auth);
    if (!mounted) return;
    if (result.code case final code?) {
      setState(() => _code = code);
      return;
    }
    if (result.notDone case final notDone?) {
      setState(() => _outcomeError = outcomeMessage(notDone, widget.kind));
    }
  });

  @override
  void dispose() {
    seconds.removeListener(_checkExpiry);
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final vaultState = Shell.of(context).vault(widget.vault);
    if (vaultState == null) return const Scaffold();
    final vaultName = isolated(nameOf(vaultState));
    void leave() => Navigator.of(context).pop();
    final code = _code;
    return FormPage(
      title: t('sync.add'),
      step: t('sync.context', {'vault': vaultName}),
      onBack: isBusy ? null : leave,
      children: [
        if (_outcomeError case (:final title, :final text)) ProblemText.text(text, title: title),
        if (code == null) ...[
          if (isBusy) Hint(t('syncSetup.uploadingBack', {'vault': vaultName})),
          SyncAuthForm(
            vault: widget.vault,
            button: t('syncSetup.newCode'),
            isBusy: isBusy,
            problem: problem,
            problemTitle: t('syncSetup.noCodeTitle'),
            onSubmit: _make,
          ),
        ] else if (_expired) ...[
          Text(t('syncSetup.pairingOver')),
          FilledButton(
            onPressed: () => setState(() {
              _code = null;
              _expired = false;
            }),
            child: Text(t('syncSetup.newCode')),
          ),
          OutlinedButton(onPressed: leave, child: Text(t('common.done'))),
        ] else ...[
          CodeDisplay(
            given: code,
            kind: 'pairing',
            vaultName: vaultName,
            storage: widget.kind,
            extra: Text(t('syncSetup.step3', {'vault': vaultName}), style: Theme.of(context).textTheme.titleMedium),
            onExpired: () => setState(() => _expired = true),
          ),
          Hint(t('syncSetup.onlyYours')),
          FilledButton(onPressed: leave, child: Text(t('common.done'))),
        ],
      ],
    );
  }
}
