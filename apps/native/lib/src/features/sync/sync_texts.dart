import '../../rust/dart.dart';
import '../../rust/dart/sync.dart';
import '../../rust/problem.dart';
import '../../ui/texts.dart';

const _minuteMs = 60 * 1000;
const _hourMs = 60 * _minuteMs;

/// The string value expected by locale `{storage, select, ...}` placeholders.
String storageKey(SyncStorageKind kind) => switch (kind) {
  SyncStorageKind.server => 'server',
  SyncStorageKind.s3 => 's3',
  SyncStorageKind.googleDrive => 'googleDrive',
  SyncStorageKind.oneDrive => 'oneDrive',
};

({String name, String owner})? cloudOf(SyncStorageKind kind) => switch (kind) {
  SyncStorageKind.googleDrive => (name: 'Google Drive', owner: 'Google'),
  SyncStorageKind.oneDrive => (name: 'OneDrive', owner: 'Microsoft'),
  _ => null,
};

String storageLabel(SyncStorageKind kind) => switch (kind) {
  SyncStorageKind.server => t('sync.server'),
  SyncStorageKind.s3 => t('sync.s3Storage'),
  SyncStorageKind.googleDrive || SyncStorageKind.oneDrive => cloudOf(kind)!.name,
};

String whereText(SyncStorageKind kind, String address, [String? account]) {
  final cloud = cloudOf(kind);
  if (cloud == null) return address;
  return account != null && account.isNotEmpty ? '${cloud.name} ($account)' : cloud.name;
}

/// How long ago, for the texts that say it. After a day only the date.
({String unit, int number, String date}) ago(int atMs, int nowMs) {
  final diff = nowMs - atMs;
  final minutes = diff ~/ _minuteMs;
  final hours = minutes ~/ 60;
  final date = dateText(atMs);
  // Also a time from later: the clock was set back.
  if (minutes < 1) return (unit: 'now', number: 0, date: date);
  if (minutes < 60) return (unit: 'minutes', number: minutes, date: date);
  return hours < 24 ? (unit: 'hours', number: hours, date: date) : (unit: 'date', number: 0, date: date);
}

/// "28 December, 11:55 (5 minutes ago)". After a day only the date and time.
String lastSyncText(int? atMs, int nowMs) {
  if (atMs == null) return t('sync.never');
  final moment = momentText(atMs);
  final passed = ago(atMs, nowMs);
  return passed.unit == 'date'
      ? moment
      : t('sync.lastAgo', {'unit': passed.unit, 'number': passed.number, 'moment': moment});
}

String offlineText(SyncOfflineReason why, int? nextMs, SyncStorageKind kind, int nowMs) {
  final storage = storageKey(kind);
  final help = switch (why) {
    SyncOfflineReason.device => t('sync.noNetwork'),
    SyncOfflineReason.unreachable => t('sync.checkServer', {'storage': storage}),
    SyncOfflineReason.slow => t('sync.maybeSlow'),
    SyncOfflineReason.busy => t('sync.cantAnswer'),
  };
  final left = (nextMs ?? nowMs) - nowMs;
  final again = left <= 0
      ? t('sync.againNow')
      : left < _minuteMs
      ? t('sync.againSoon')
      : t('sync.againIn', {'number': (left / _minuteMs).round()});
  return t('sync.offlineText', {'help': help, 'again': again});
}

({String text, bool asks}) syncLineText(SyncView view, Safety? safety, int nowMs) {
  if (safety?.waitsFor == Access.password) return (text: t('sync.confirmPassword'), asks: true);
  if (safety?.waitsFor == Access.kit) return (text: t('sync.confirmKit'), asks: true);
  if (view.isWaitingForAccess) return (text: t('sync.confirmPassword'), asks: true);
  final state = view.state;
  switch (state.kind) {
    case SyncLiveKind.synced:
      if (view.notes.isNotEmpty) return (text: t('sync.lookAtNotes'), asks: true);
      final at = view.syncedAtMs;
      if (at == null) return (text: t('sync.synced'), asks: false);
      final passed = ago(at, nowMs);
      return (
        text: t('sync.syncedAgo', {'unit': passed.unit, 'number': passed.number, 'date': passed.date}),
        asks: false,
      );
    case SyncLiveKind.partly:
      return (text: t('sync.partly'), asks: true);
    case SyncLiveKind.waiting:
      return (text: t('sync.waiting'), asks: false);
    case SyncLiveKind.uploading:
      return (text: t('sync.uploading'), asks: false);
    case SyncLiveKind.syncing:
      return (text: t('sync.syncing'), asks: false);
    case SyncLiveKind.offline:
      final storage = storageKey(view.kind);
      final cloud = cloudOf(view.kind)?.name ?? '';
      return switch (state.offline ?? SyncOfflineReason.device) {
        SyncOfflineReason.device => (text: t('sync.offline'), asks: false),
        SyncOfflineReason.unreachable => (
          text: t('sync.unreachable', {'storage': storage, 'cloud': cloud}),
          asks: false,
        ),
        SyncOfflineReason.slow => (text: t('sync.slow', {'storage': storage, 'cloud': cloud}), asks: false),
        SyncOfflineReason.busy => (text: t('sync.busy', {'storage': storage, 'cloud': cloud}), asks: false),
      };
    case SyncLiveKind.pausedAsks:
    case SyncLiveKind.pausedStopped:
    case SyncLiveKind.pausedProblem:
      return (text: t('sync.paused'), asks: true);
  }
}

({String title, String text}) noteText(SyncNoteItem note) {
  String namesList(String fallback) => listText([for (final name in note.names) name.isEmpty ? fallback : name]);
  return switch (note.kind) {
    SyncNoteKind.missing => (
      title: t('sync.missingTitle'),
      text: t('sync.missing', {'names': namesList(t('sync.unnamedInText'))}),
    ),
    SyncNoteKind.older => (
      title: t('sync.olderTitle'),
      text: t('sync.older', {'names': namesList(t('sync.unnamedInText'))}),
    ),
    SyncNoteKind.unreadable => (
      title: t('sync.unreadableTitle'),
      text: t('sync.unreadable', {'names': namesList(t('sync.unnamedInText'))}),
    ),
    SyncNoteKind.newer => (
      title: t('sync.newerTitle'),
      text: t('sync.newer', {'names': namesList(t('sync.unnamedInText'))}),
    ),
    SyncNoteKind.removedChanged => (
      title: t('sync.removedChangedTitle'),
      text: t('sync.removedChanged', {'names': namesList(t('sync.unnamedInText'))}),
    ),
    SyncNoteKind.lost => (title: t('sync.lostTitle'), text: t('sync.lost')),
    SyncNoteKind.back => (
      title: t('sync.backTitle', {'number': note.ids.length}),
      text: t('sync.back', {'number': note.ids.length, 'names': namesList(t('sync.unnamedEntryInText'))}),
    ),
  };
}

enum SyncPauseAction { review, join, manage, follow, fix }

({String title, String text, SyncPauseAction? action})? pauseText(SyncView view) {
  final state = view.state;
  final cloud = cloudOf(view.kind);
  final storage = storageKey(view.kind);
  if (state.kind == SyncLiveKind.pausedAsks) {
    return (title: t('sync.askTitle'), text: t('sync.ask'), action: SyncPauseAction.review);
  }
  if (state.kind == SyncLiveKind.pausedStopped) {
    return switch (state.stopped) {
      SyncStopped.removed => (title: t('sync.removedTitle'), text: t('sync.removed'), action: SyncPauseAction.join),
      SyncStopped.tooLarge => (title: t('sync.vaultTooLargeTitle'), text: t('sync.vaultTooLarge'), action: null),
      SyncStopped.tooLargeTogether => (
        title: t('sync.togetherTooLargeTitle'),
        text: t('sync.togetherTooLarge'),
        action: null,
      ),
      SyncStopped.newerVersion => (title: t('sync.update'), text: t('sync.newerVersion'), action: null),
      SyncStopped.moved => (title: t('sync.elsewhereTitle'), text: t('sync.elsewhere'), action: SyncPauseAction.follow),
      SyncStopped.freshKeys => (
        title: t('sync.freshKeysTitle'),
        text: t('sync.freshKeys'),
        action: SyncPauseAction.join,
      ),
      null => (title: t('sync.paused'), text: t('errors.other'), action: null),
    };
  }
  if (state.kind != SyncLiveKind.pausedProblem) return null;
  final problem = state.problem;
  if (problem == null) return (title: t('sync.paused'), text: t('errors.other'), action: null);
  if (problem == Problem.refused) {
    if (cloud != null) {
      final failed = failureText(problem, view.kind);
      return (title: failed.title, text: failed.text, action: null);
    }
    return view.kind == SyncStorageKind.server
        ? (
            title: t('sync.refusedTitle', {'storage': storage}),
            text: t('sync.accessEnded'),
            action: SyncPauseAction.manage,
          )
        : (
            title: t('sync.refusedTitle', {'storage': storage}),
            text: t('sync.refusedNow'),
            action: SyncPauseAction.fix,
          );
  }
  if (problem == Problem.gone) {
    return (
      title: t('sync.goneTitle'),
      text: cloud != null ? t('sync.goneCloud', {'cloud': cloud.name}) : t('sync.gone', {'address': view.address}),
      action: SyncPauseAction.fix,
    );
  }
  final failed = failureText(problem, view.kind);
  return (title: failed.title, text: failed.text, action: null);
}

({String title, String text}) failureText(Problem problem, SyncStorageKind kind) {
  final isServer = kind == SyncStorageKind.server;
  final storage = storageKey(kind);
  final cloud = cloudOf(kind);
  if (cloud != null) {
    final special = _cloudFailureText(problem, storage, cloud.name, cloud.owner);
    if (special != null) return special;
  }
  return switch (problem) {
    Problem.offline => (title: t('sync.noAnswerTitle'), text: t('sync.noAnswer')),
    Problem.slow => (title: t('sync.lateTitle'), text: t('sync.late', {'storage': storage})),
    Problem.refused =>
      isServer
          ? (title: t('sync.refusedTitle', {'storage': storage}), text: t('sync.refusedServer'))
          : (title: t('sync.keyRefusedTitle'), text: t('sync.keyRefused')),
    Problem.gone =>
      isServer
          ? (title: t('sync.notOnServerTitle'), text: t('sync.notOnServer'))
          : (title: t('sync.nothingThereTitle'), text: t('sync.nothingThere')),
    Problem.conflict || Problem.busy => (title: t('sync.storageBusyTitle'), text: t('sync.tryInMoment')),
    Problem.full => (title: t('sync.fullTitle', {'storage': storage}), text: t('sync.full')),
    Problem.tooLarge => (title: t('import.tooLargeTitle'), text: t('sync.tooLarge')),
    Problem.notStorage =>
      isServer
          ? (title: t('sync.notServerTitle'), text: t('sync.notServer'))
          : (title: t('sync.notStorageTitle'), text: t('sync.notStorage')),
    Problem.clock => (title: t('sync.clockTitle'), text: t('sync.clock')),
    Problem.region => (title: t('sync.regionTitle'), text: t('sync.region')),
    Problem.account => (title: t('sync.accountTitle'), text: t('sync.account')),
    Problem.signIn => (title: t('sync.signInTitle'), text: t('sync.signInText')),
    Problem.code => (title: t('sync.codeTitle'), text: t('sync.code')),
    Problem.taken => (title: t('sync.takenTitle'), text: t('sync.taken')),
    Problem.unread => (title: t('syncSetup.unreadTitle'), text: t('syncSetup.unread')),
    _ => (title: t('syncSetup.notConnectedTitle'), text: t('syncSetup.notConnected')),
  };
}

({String title, String text})? _cloudFailureText(Problem problem, String storage, String cloud, String owner) =>
    switch (problem) {
      Problem.offline => (title: t('sync.cloudOfflineTitle', {'owner': owner}), text: t('sync.cloudOffline')),
      Problem.slow ||
      Problem.busy ||
      Problem.conflict => (title: t('sync.cloudBusyTitle', {'cloud': cloud}), text: t('sync.tryInMoment')),
      Problem.refused => (
        title: t('sync.cloudRefusedTitle', {'owner': owner}),
        text: t('sync.cloudRefused', {'storage': storage}),
      ),
      Problem.gone => (title: t('sync.cloudGoneTitle'), text: t('sync.cloudGone', {'cloud': cloud})),
      Problem.full => (title: t('sync.cloudFullTitle', {'owner': owner}), text: t('sync.full')),
      Problem.notStorage => (title: t('sync.cloudNotStorageTitle', {'cloud': cloud}), text: t('sync.cloudNotStorage')),
      Problem.account => (title: t('sync.cloudAccountTitle', {'owner': owner}), text: t('sync.cloudAccount')),
      Problem.signIn => (
        title: t('sync.cloudSignInTitle', {'owner': owner}),
        text: t('sync.cloudSignIn', {'owner': owner}),
      ),
      _ => null,
    };

String deviceNameOf(List<SyncDeviceView> devices, String id) {
  final device = devices.where((item) => item.id == id).firstOrNull;
  final name = device?.name;
  if (name != null && name.isNotEmpty) return name;
  return device != null && device.name == null ? t('sync.unknownDevice') : t('sync.unnamedDevice');
}

/// Devices that gained access through [id], transitively. Never [id] itself or this device.
List<SyncDeviceView> addedThrough(List<SyncDeviceView> devices, String id) {
  final found = <String>{};
  final queue = [id];
  while (queue.isNotEmpty) {
    final by = queue.removeLast();
    for (final device in devices) {
      if (device.addedBy == by && device.id != id && !device.isThis && found.add(device.id)) {
        queue.add(device.id);
      }
    }
  }
  return [
    for (final device in devices)
      if (found.contains(device.id)) device,
  ];
}

/// Devices that might have entered through [id] because the device that added them is unknown.
List<SyncDeviceView> perhapsThrough(
  List<SyncDeviceView> devices,
  String id, [
  Set<String> kinds = const {'known', 'unknown'},
]) {
  final sure = {for (final device in addedThrough(devices, id)) device.id};
  final found = <String>{};
  for (final device in devices) {
    if (!device.isThis && device.lostAdder != null && kinds.contains(device.lostAdder)) {
      found.add(device.id);
      for (final child in addedThrough(devices, device.id)) {
        found.add(child.id);
      }
    }
  }
  return [
    for (final device in devices)
      if (device.id != id && !sure.contains(device.id) && found.contains(device.id)) device,
  ];
}

String deviceSeenText(int atMs, SyncStorageKind kind, int nowMs) {
  final passed = ago(atMs, nowMs);
  if (kind != SyncStorageKind.server) {
    return t('sync.savedAgo', {'unit': passed.unit, 'number': passed.number, 'date': passed.date});
  }
  return nowMs - atMs < 2 * _hourMs
      ? t('sync.seenLately')
      : t('sync.seenAgo', {'unit': passed.unit, 'number': passed.number, 'date': passed.date});
}

/// `null` if the code has no expiry, `''` if it has expired, or `m:ss`.
String? formatCountdown(int? endsMs, int nowMs) {
  if (endsMs == null) return null;
  final left = endsMs - nowMs;
  if (left <= 0) return '';
  final seconds = (left / 1000).ceil();
  final minutes = seconds ~/ 60;
  final rest = (seconds % 60).toString().padLeft(2, '0');
  return '$minutes:$rest';
}
