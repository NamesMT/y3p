import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../app/shell.dart';
import '../../rust/dart/sync.dart';
import '../../rust/problem.dart';
import '../../ui/parts.dart';
import '../../ui/texts.dart';
import 'sync.dart';
import 'sync_parts.dart';
import 'sync_texts.dart';

const _monthMs = 30 * 24 * 3600 * 1000;

/// Lists devices synced with a vault and lets the user remove devices.
class DevicesPage extends StatefulWidget {
  const DevicesPage({super.key, required this.vault, required this.kind, this.oldKind});

  final String vault;
  final SyncStorageKind kind;
  final SyncStorageKind? oldKind;

  @override
  State<DevicesPage> createState() => _DevicesPageState();
}

class _DevicesPageState extends State<DevicesPage> with Try {
  List<SyncDeviceView>? _devices;
  ({String title, String text})? _failure;
  String? _chosenId;
  bool? _isLost;
  final Set<String> _also = {};
  bool _missingChoice = false;
  ({List<String> names, List<String> changed, List<String> unread})? _removed;
  String? _notice;

  @override
  void initState() {
    super.initState();
    unawaited(_load());
  }

  Future<void> _load() => attempt(() async {
    setState(() => _failure = null);
    try {
      final result = await syncDevices(vault: widget.vault);
      if (!mounted) return;
      if (result.devices case final devices?) {
        setState(() => _devices = devices);
        return;
      }
      if (result.notDone case final notDone?) {
        setState(() => _failure = outcomeMessage(notDone, widget.kind));
      }
    } on Problem catch (error) {
      if (mounted) setState(() => _failure = failureText(error, widget.kind));
    }
  });

  void _choose(String id) {
    final devices = _devices ?? const [];
    final preselect = {
      for (final device in addedThrough(devices, id)) device.id,
      for (final device in perhapsThrough(devices, id, const {'unknown'})) device.id,
    };
    setState(() {
      _chosenId = id;
      _isLost = null;
      _missingChoice = false;
      _also
        ..clear()
        ..addAll(preselect);
    });
  }

  Future<void> _remove(String chosenId) async {
    final isLost = _isLost;
    if (isLost == null) {
      setState(() => _missingChoice = true);
      return;
    }
    final devices = _devices ?? const [];
    final added = addedThrough(devices, chosenId);
    final perhaps = isLost ? perhapsThrough(devices, chosenId) : const <SyncDeviceView>[];
    final selectedIds = [
      chosenId,
      for (final device in [...added, ...perhaps])
        if (_also.contains(device.id)) device.id,
    ];
    final shownIds = [for (final device in devices) device.id];
    final names = [for (final id in selectedIds) deviceNameOf(devices, id)];
    setState(() => _chosenId = null);
    await attempt(() async {
      setState(() {
        _failure = null;
        _notice = null;
      });
      try {
        final result = await removeSyncDevices(vault: widget.vault, chosen: selectedIds, shown: shownIds);
        if (!mounted) return;
        if (result.done) {
          setState(() => _removed = (names: names, changed: result.changed, unread: result.unread));
          final refreshed = await syncDevices(vault: widget.vault);
          if (mounted && refreshed.devices != null) setState(() => _devices = refreshed.devices);
          return;
        }
        setState(() {
          _failure = result.notDone != null
              ? (outcomeMessage(result.notDone!, widget.kind) ??
                    (
                      title: t('sync.notRemoved'),
                      text: widget.kind == SyncStorageKind.server ? t('sync.removeServer') : t('sync.removeStorage'),
                    ))
              : (title: t('sync.notRemoved'), text: t('errors.other'));
        });
      } on Problem catch (error) {
        if (mounted) setState(() => _failure = failureText(error, widget.kind));
      }
    });
  }

  Future<void> _trust(List<String> ids) => attempt(() async {
    setState(() => _failure = null);
    try {
      final outcome = await trustRemovedDevices(vault: widget.vault, devices: ids);
      if (!mounted) return;
      if (outcome.kind == SyncOutcomeKind.ask) {
        await Navigator.of(context)
            .push(MaterialPageRoute<void>(builder: (_) => SyncQuestionPage(vault: widget.vault)));
      } else if (outcome.kind == SyncOutcomeKind.synced) {
        setState(() {
          _removed = null;
          _notice = t('sync.tookOver');
        });
      }
    } on Problem catch (error) {
      if (mounted) setState(() => _failure = failureText(error, widget.kind));
    }
  });

  String _subtitle(SyncDeviceView device, List<SyncDeviceView> all, int nowMs) {
    final parts = <String>[];
    if (device.addedMs case final addedMs?) {
      final date = dateText(addedMs);
      final by = device.addedBy;
      parts.add(
        by != null && all.any((item) => item.id == by)
            ? t('sync.addedBy', {'date': date, 'name': deviceNameOf(all, by)})
            : t('sync.added', {'date': date}),
      );
    }
    if (device.seenMs case final seenMs?) {
      parts.add(deviceSeenText(seenMs, widget.kind, nowMs));
    }
    parts.add(t('sync.deviceId', {'id': device.id.length > 4 ? device.id.substring(0, 4) : device.id}));
    return parts.join(' · ');
  }

  @override
  Widget build(BuildContext context) {
    final vaultState = Shell.of(context).vault(widget.vault);
    if (vaultState == null) return const Scaffold();
    final vaultName = isolated(nameOf(vaultState));
    final devices = _devices;
    final chosenId = _chosenId;
    if (chosenId != null && devices != null) {
      final name = deviceNameOf(devices, chosenId);
      final added = addedThrough(devices, chosenId);
      final perhaps = _isLost == true ? perhapsThrough(devices, chosenId) : const <SyncDeviceView>[];
      return FormPage(
        title: t('sync.removeTitle', {'name': name}),
        step: t('sync.contextDevices', {'vault': vaultName}),
        onBack: () => setState(() => _chosenId = null),
        children: [
          Text(t('sync.removeAbout', {'vault': vaultName})),
          RadioGroup<bool>(
            groupValue: _isLost,
            onChanged: (value) => setState(() {
              _isLost = value;
              _missingChoice = false;
            }),
            child: Column(
              children: [
                RadioListTile(
                  contentPadding: EdgeInsets.zero,
                  value: false,
                  title: Text(t('sync.stillHave')),
                  subtitle: Text(t('sync.stillHaveHint')),
                ),
                RadioListTile(
                  contentPadding: EdgeInsets.zero,
                  value: true,
                  title: Text(t('sync.isLost')),
                  subtitle: Text(t('sync.isLostHint')),
                ),
              ],
            ),
          ),
          if (_missingChoice) ProblemText.text(t('sync.chooseOne')),
          if (_isLost == true)
            Warning(title: t('sync.notEnoughTitle'), text: t('sync.notEnough', {'vault': vaultName})),
          if (widget.kind == SyncStorageKind.s3) Warning(title: t('sync.noLockOutTitle'), text: t('sync.noLockOut')),
          if (widget.oldKind == SyncStorageKind.s3)
            Warning(title: t('sync.oldAccessTitle'), text: t('sync.oldKey', {'vault': vaultName})),
          if (added.isNotEmpty) ...[
            Section(t('sync.alsoRemove')),
            for (final item in added)
              CheckboxListTile(
                contentPadding: EdgeInsets.zero,
                value: _also.contains(item.id),
                onChanged: (checked) => setState(() {
                  checked == true ? _also.add(item.id) : _also.remove(item.id);
                }),
                title: Text(deviceNameOf(devices, item.id)),
              ),
          ],
          if (perhaps.isNotEmpty) ...[
            Section(t('sync.alsoOthers')),
            Text(t('sync.alsoOthersAbout', {'name': name})),
            for (final item in perhaps)
              CheckboxListTile(
                contentPadding: EdgeInsets.zero,
                value: _also.contains(item.id),
                onChanged: (checked) => setState(() {
                  checked == true ? _also.add(item.id) : _also.remove(item.id);
                }),
                title: Text(deviceNameOf(devices, item.id)),
              ),
          ],
          FilledButton(onPressed: () => _remove(chosenId), child: Text(t('common.remove'))),
          OutlinedButton(onPressed: () => setState(() => _chosenId = null), child: Text(t('common.cancel'))),
        ],
      );
    }

    final nowMs = DateTime.now().millisecondsSinceEpoch;
    final errorColour = Theme.of(context).colorScheme.error;
    void leave() => Navigator.of(context).pop();
    return FormPage(
      title: t('sync.devices'),
      step: t('sync.context', {'vault': vaultName}),
      onBack: isBusy ? null : leave,
      children: [
        if (_removed case final removed?)
          Warning(
            title: t('sync.wasRemoved', {'number': removed.names.length, 'names': listText(removed.names)}),
            text: removed.changed.isNotEmpty
                ? t('sync.wasChanged', {'vault': vaultName})
                : removed.unread.isNotEmpty
                ? t('sync.wasUnread')
                : t('sync.wasFine', {'vault': vaultName}),
            isQuiet: removed.changed.isEmpty && removed.unread.isEmpty,
            button: removed.changed.isNotEmpty ? t('sync.takeOver') : null,
            onPressed: removed.changed.isNotEmpty && !isBusy ? () => _trust(removed.changed) : null,
          ),
        if (_notice case final notice?) Warning(title: notice, isQuiet: true),
        if (_failure case (:final title, :final text)) ProblemText.text(text, title: title),
        if (devices == null && _failure == null) Hint(t('sync.asking', {'storage': storageKey(widget.kind)})),
        if (devices != null)
          for (final device in devices)
            Container(
              padding: const EdgeInsets.only(bottom: 12),
              decoration: BoxDecoration(
                border: Border(bottom: BorderSide(color: Theme.of(context).colorScheme.outlineVariant)),
              ),
              child: Row(
                crossAxisAlignment: CrossAxisAlignment.start,
                spacing: 8,
                children: [
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      spacing: 2,
                      children: [
                        Text(
                          device.isThis
                              ? t('sync.isThis', {'name': deviceNameOf(devices, device.id)})
                              : deviceNameOf(devices, device.id),
                          style: const TextStyle(fontWeight: FontWeight.w600),
                        ),
                        Text(_subtitle(device, devices, nowMs), style: Theme.of(context).textTheme.bodySmall),
                        if (device.name == null)
                          Text(
                            t('sync.notInVault', {'vault': vaultName}),
                            style: TextStyle(color: errorColour, fontWeight: FontWeight.w600),
                          )
                        else if (device.isRemoved)
                          Text(
                            t('sync.removedHasAccess'),
                            style: TextStyle(color: errorColour, fontWeight: FontWeight.w600),
                          )
                        else if (device.lostAdder == 'unknown')
                          Text(
                            t('sync.unknownAdder', {'vault': vaultName}),
                            style: TextStyle(color: errorColour, fontWeight: FontWeight.w600),
                          )
                        else if (device.hasOldPassword || device.hasOldKit)
                          Text(
                            t('sync.opensWithOld', {'what': device.hasOldPassword ? 'password' : 'kit'}),
                            style: TextStyle(color: errorColour, fontWeight: FontWeight.w600),
                          )
                        else if (!device.isThis && device.seenMs != null && nowMs - device.seenMs! > _monthMs)
                          Text(
                            t('sync.notHeard'),
                            style: TextStyle(color: errorColour, fontWeight: FontWeight.w600),
                          ),
                      ],
                    ),
                  ),
                  if (!device.isThis)
                    TextButton(onPressed: isBusy ? null : () => _choose(device.id), child: Text(t('common.remove'))),
                ],
              ),
            ),
        if (_failure != null)
          FilledButton(onPressed: isBusy ? null : _load, child: Text(t('common.tryAgain')))
        else if (devices != null)
          FilledButton(
            onPressed: isBusy
                ? null
                : () => Navigator.of(context).push(
                    MaterialPageRoute<void>(
                      builder: (_) => AddDevicePage(vault: widget.vault, kind: widget.kind),
                    ),
                  ),
            child: Text(t('sync.add')),
          ),
        OutlinedButton(onPressed: isBusy ? null : leave, child: Text(t('common.done'))),
      ],
    );
  }
}
