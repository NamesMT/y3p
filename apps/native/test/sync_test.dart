import 'package:flutter_test/flutter_test.dart';
import 'package:intl/date_symbol_data_local.dart';
import 'package:material_ui/material_ui.dart';
import 'package:y3p/src/entries.dart';
import 'package:y3p/src/fresh.dart';
import 'package:y3p/src/look.dart';
import 'package:y3p/src/restore.dart';
import 'package:y3p/src/rust/dart.dart';
import 'package:y3p/src/rust/dart/entries.dart';
import 'package:y3p/src/rust/dart/fresh.dart';
import 'package:y3p/src/rust/dart/sync.dart';
import 'package:y3p/src/rust/frb_generated.dart';
import 'package:y3p/src/rust/problem.dart';
import 'package:y3p/src/rust/settings.dart';
import 'package:y3p/src/shell.dart';
import 'package:y3p/src/start.dart';
import 'package:y3p/src/sync.dart';
import 'package:y3p/src/sync_join.dart';
import 'package:y3p/src/sync_texts.dart';
import 'package:y3p/src/texts.dart';

class _SyncApi extends Fake implements RustLibApi {
  List<SyncEntryAnswer>? answers;
  (String, String, bool)? ticked;

  @override
  Future<List<VaultState>> crateDartVaults() async => const [];

  @override
  Future<Stream<void>> crateDartWatch() async => const Stream<void>.empty();

  @override
  Future<SyncQuestionView?> crateDartSyncTakeSyncQuestion({required String vault}) async => const SyncQuestionView(
    tooLarge: false,
    entries: [
      SyncRemovedEntry(id: 'e1', name: 'Bank', isErased: true, removalCode: 1),
      SyncRemovedEntry(id: 'e2', name: 'Forum', isErased: false, removalCode: 0),
    ],
  );

  @override
  Future<SyncOutcomeView> crateDartSyncAnswerSyncQuestion({
    required String vault,
    required List<SyncEntryAnswer> answers,
  }) async {
    this.answers = answers;
    return const SyncOutcomeView(
      kind: SyncOutcomeKind.synced,
      isUploaded: true,
      isLost: false,
      unread: [],
      askCount: 0,
      tooLarge: false,
    );
  }

  @override
  Future<FreshGuideView?> crateDartFreshFreshGuide({required String vault}) async => const FreshGuideView(
    fromVault: 'old',
    fromName: 'Old',
    fromIsOpen: true,
    fromIsRemoved: false,
    fromStorage: SyncStorageKind.server,
    newHasKit: true,
    newIsBackedUp: true,
    newIsSynced: false,
    newOtherDevices: false,
    entries: [
      FreshEntry(id: 'f1', name: 'Email', account: 'a@b.test', isDone: false, hasPasskey: true, hasRecoveryCodes: true),
      FreshEntry(id: 'f2', name: 'Git', isDone: true, hasPasskey: false, hasRecoveryCodes: false),
    ],
    doneCount: 1,
    totalCount: 2,
    refused: 0,
    conflicts: 0,
  );

  @override
  Future<void> crateDartFreshTickFresh({required String vault, required String entry, required bool isDone}) async {
    ticked = (vault, entry, isDone);
  }

  @override
  Future<Code> crateDartEntriesCode({required String vault, required String entry}) async =>
      Code(digits: '123456', endMs: DateTime.now().millisecondsSinceEpoch + 20_000, period: 30);
}

Widget _shell(Widget child) => MaterialApp(
  theme: look('calm', Brightness.light),
  home: Shell(
    vaults: const [
      VaultState(
        id: 'home',
        number: 1,
        name: 'Home',
        isOpen: true,
        hasFingerprint: false,
        isPasswordDue: false,
        showsName: true,
        savedMs: 1,
        isReadOnly: false,
        cameBack: [],
      ),
    ],
    settings: const Settings(
      lockAfter: 5,
      lockWithScreen: true,
      allowScreenshots: false,
      hideAfter: 10,
      showsCodes: false,
      look: 'calm',
      mode: 'system',
    ),
    deviceName: 'Phone',
    language: 'en',
    choose: (_) {},
    addVault: () {},
    forgotPassword: (_, _) async {},
    child: child,
  ),
);

SyncView _view({
  SyncStorageKind kind = SyncStorageKind.server,
  SyncLiveState? state,
  int? syncedAtMs,
  bool isWaitingForAccess = false,
  List<SyncNoteItem> notes = const [],
}) => SyncView(
  kind: kind,
  address: 'https://sync.example',
  state: state ?? const SyncLiveState(kind: SyncLiveKind.synced, devices: []),
  syncedAtMs: syncedAtMs,
  isNew: false,
  isWaitingForAccess: isWaitingForAccess,
  thisDeviceName: 'Phone',
  notes: notes,
  hasQuestion: false,
);

SyncDeviceView _device(String id, {String? name, bool isThis = false, String? addedBy, String? lostAdder}) =>
    SyncDeviceView(
      id: id,
      name: name ?? id,
      isThis: isThis,
      isRemoved: false,
      addedBy: addedBy,
      lostAdder: lostAdder,
      hasFile: true,
      hasOldPassword: false,
      hasOldKit: false,
    );

void main() {
  final api = _SyncApi();

  setUpAll(() async {
    await initializeDateFormatting();
    RustLib.initMock(api: api);
    useTexts('en', {});
  });

  for (final action in ['create', 'restore', 'join']) {
    testWidgets('First start offers all vault options and opens $action', (tester) async {
      await tester.pumpWidget(
        _shell(
          Start(
            isFirst: true,
            deviceName: 'Phone',
            onCompare: (_, _) {},
            onDone: (_, _) {},
            onRestored: (_, _) {},
            onJoined: (_) {},
          ),
        ),
      );
      await tester.pumpAndSettle();
      for (final label in ['start.welcome', 'start.create', 'start.restore', 'start.join']) {
        expect(find.text(label), findsOneWidget);
      }
      final button = find.text('start.$action');
      await tester.ensureVisible(button);
      await tester.pumpAndSettle();
      await tester.tap(button);
      await tester.pumpAndSettle();
      expect(find.text('start.welcome'), findsNothing);
      expect(switch (action) {
        'join' => find.byType(JoinVaultPage),
        'restore' => find.byType(Restore),
        _ => find.text('start.createVault'),
      }, findsOneWidget);
    });
  }

  group('sync_texts', () {
    test('ago and lastSyncText handle now, minutes, hours, and older dates', () {
      const now = 1_767_000_000_000;
      expect(ago(now - 10_000, now).unit, 'now');
      expect(ago(now + 10_000, now).unit, 'now');
      expect(ago(now - 5 * 60_000, now), (unit: 'minutes', number: 5, date: dateText(now - 5 * 60_000)));
      expect(ago(now - 3 * 3_600_000, now).unit, 'hours');
      expect(ago(now - 3 * 3_600_000, now).number, 3);
      expect(ago(now - 25 * 3_600_000, now).unit, 'date');
      expect(lastSyncText(null, now), 'sync.never');
      expect(lastSyncText(now - 25 * 3_600_000, now), momentText(now - 25 * 3_600_000));
      expect(lastSyncText(now - 5 * 60_000, now), 'sync.lastAgo');
    });

    test('offlineText and syncLineText prioritise waitsFor, notes, partly, and paused', () {
      const now = 1_767_000_000_000;
      expect(offlineText(SyncOfflineReason.device, now + 120_000, SyncStorageKind.server, now), 'sync.offlineText');
      const kitWait = Safety(vaultName: 'Home', isStrict: false, hasKit: true, waitsFor: Access.kit);
      expect(syncLineText(_view(), kitWait, now), (text: 'sync.confirmKit', asks: true));
      const pwWait = Safety(vaultName: 'Home', isStrict: false, hasKit: true, waitsFor: Access.password);
      expect(syncLineText(_view(), pwWait, now), (text: 'sync.confirmPassword', asks: true));
      expect(syncLineText(_view(isWaitingForAccess: true), null, now), (text: 'sync.confirmPassword', asks: true));
      expect(
        syncLineText(
          _view(
            notes: const [SyncNoteItem(kind: SyncNoteKind.lost, names: [], ids: [])],
          ),
          null,
          now,
        ),
        (text: 'sync.lookAtNotes', asks: true),
      );
      expect(
        syncLineText(
          _view(
            state: const SyncLiveState(kind: SyncLiveKind.partly, devices: ['A']),
          ),
          null,
          now,
        ),
        (text: 'sync.partly', asks: true),
      );
      expect(
        syncLineText(
          _view(
            state: const SyncLiveState(kind: SyncLiveKind.pausedAsks, devices: []),
          ),
          null,
          now,
        ),
        (text: 'sync.paused', asks: true),
      );
    });

    test('pauseText and failureText distinguish server from S3', () {
      expect(
        pauseText(
          _view(
            kind: SyncStorageKind.server,
            state: const SyncLiveState(kind: SyncLiveKind.pausedProblem, devices: [], problem: Problem.refused),
          ),
        )?.action,
        SyncPauseAction.manage,
      );
      expect(
        pauseText(
          _view(
            kind: SyncStorageKind.s3,
            state: const SyncLiveState(kind: SyncLiveKind.pausedProblem, devices: [], problem: Problem.refused),
          ),
        )?.action,
        SyncPauseAction.fix,
      );
      expect(failureText(Problem.refused, SyncStorageKind.server).title, 'sync.refusedTitle');
      expect(failureText(Problem.refused, SyncStorageKind.s3).title, 'sync.keyRefusedTitle');
      expect(failureText(Problem.gone, SyncStorageKind.server).title, 'sync.notOnServerTitle');
      expect(failureText(Problem.gone, SyncStorageKind.s3).title, 'sync.nothingThereTitle');
    });

    test('addedThrough and perhapsThrough follow transitive device links', () {
      final devices = [
        _device('self', isThis: true),
        _device('a'),
        _device('b', addedBy: 'a'),
        _device('c', addedBy: 'b'),
        _device('u', lostAdder: 'unknown'),
        _device('u2', addedBy: 'u'),
        _device('k', lostAdder: 'known'),
      ];
      expect(addedThrough(devices, 'a').map((d) => d.id), ['b', 'c']);
      expect(perhapsThrough(devices, 'a', const {'unknown'}).map((d) => d.id), ['u', 'u2']);
      expect(perhapsThrough(devices, 'a').map((d) => d.id), ['u', 'u2', 'k']);
    });

    test('formatCountdown formats expiry cleanly', () {
      const now = 100_000;
      expect(formatCountdown(null, now), isNull);
      expect(formatCountdown(now, now), '');
      expect(formatCountdown(now - 5_000, now), '');
      expect(formatCountdown(now + 65_000, now), '1:05');
      expect(formatCountdown(now + 599_500, now), '10:00');
    });
  });

  testWidgets('SyncQuestionPage sends chosen keep flags', (tester) async {
    api.answers = null;
    await tester.pumpWidget(_shell(const SyncQuestionPage(vault: 'home')));
    await tester.pumpAndSettle();

    expect(find.text('Bank'), findsOneWidget);
    expect(find.text('Forum'), findsOneWidget);
    await tester.tap(find.text('Bank'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('sync.keepSome'));
    await tester.pumpAndSettle();

    expect(api.answers, const [
      SyncEntryAnswer(id: 'e1', removalCode: 1, keep: true),
      SyncEntryAnswer(id: 'e2', removalCode: 0, keep: false),
    ]);
  });

  testWidgets('FreshChecklistPage shows hints and ticks entries', (tester) async {
    api.ticked = null;
    await tester.pumpWidget(_shell(const FreshChecklistPage(vault: 'home')));
    await tester.pumpAndSettle();

    expect(find.text('Email'), findsOneWidget);
    expect(find.text('sitePasskeys.inEntry\nfresh.newCodes'), findsOneWidget);
    await tester.tap(find.text('Email'));
    await tester.pumpAndSettle();

    expect(api.ticked, ('home', 'f1', true));
  });

  testWidgets('RunningCode exposes remaining validity in semantics label', (tester) async {
    useTexts('en', {'entry.secondsLeft': '{seconds}s left'});
    addTearDown(() => useTexts('en', {}));
    final handle = tester.ensureSemantics();
    try {
      await tester.pumpWidget(
        _shell(
          const Scaffold(
            body: RunningCode(vault: 'home', entry: 'c1'),
          ),
        ),
      );
      await tester.pump();
      await tester.pump();

      expect(find.text('123 456'), findsOneWidget);
      final node = tester.getSemantics(find.text('123 456'));
      expect(node.label, matches(RegExp(r'^1 2 3 4 5 6, \d+s left$')));
    } finally {
      handle.dispose();
    }
  });
}
