import 'package:flutter_test/flutter_test.dart';
import 'package:intl/date_symbol_data_local.dart';
import 'package:material_ui/material_ui.dart';
import 'package:y3p/src/app/shell.dart';
import 'package:y3p/src/features/backup/backup.dart';
import 'package:y3p/src/features/backup/compare.dart';
import 'package:y3p/src/features/backup/recovery.dart';
import 'package:y3p/src/platform/host.dart';
import 'package:y3p/src/rust/dart.dart';
import 'package:y3p/src/rust/dart/entries.dart';
import 'package:y3p/src/rust/dart/safety.dart';
import 'package:y3p/src/rust/frb_generated.dart';
import 'package:y3p/src/rust/settings.dart';
import 'package:y3p/src/ui/look.dart';
import 'package:y3p/src/ui/texts.dart';

class _Api extends Fake implements RustLibApi {
  List<Pick>? saved;

  @override
  Future<Comparison> crateDartSafetyCompareBackup({
    required String vault,
    required List<int> backup,
    String? password,
  }) async => const Comparison(
    needsNewerVersion: false,
    hasUnknown: false,
    differences: [
      Difference(
        entry: 'one',
        kind: Kind.password,
        name: 'Forum',
        isLocked: false,
        here: Place.live,
        canTake: true,
        isDamaged: false,
        hasConflict: false,
        fields: [
          DifferentField(field: FieldKind.name, inHistory: false),
          DifferentField(field: FieldKind.password, inHistory: true),
        ],
      ),
    ],
  );

  @override
  Future<Revealed> crateDartSafetyRevealDifference({
    required String entry,
    required int field,
    required bool there,
  }) async => Revealed(text: there ? 'earlier value' : 'current value');

  @override
  Future<int> crateDartSafetyBringBack({required List<Pick> picks}) async {
    saved = picks;
    return 0;
  }

  @override
  Future<void> crateDartSafetyCloseComparison() async {}
}

void main() {
  final api = _Api();
  setUpAll(() async {
    await initializeDateFormatting();
    RustLib.initMock(api: api);
    useTexts('en', {});
  });

  test('confirmation takes priority over exporting a backup', () {
    const safety = Safety(vaultName: 'Home', isStrict: false, hasKit: false, waitsFor: Access.kit);
    expect(dangerOf(safety), 'sync.confirmKit');
  });

  testWidgets('reports missing vaults, missing changes and lost access separately', (tester) async {
    await tester.pumpWidget(
      MaterialApp(
        theme: look('calm', Brightness.light),
        home: const Scaffold(
          body: SingleChildScrollView(
            child: DamageReport(
              report: Damage(
                isListWhole: false,
                vaults: [
                  DamagedVault(number: 1, lacksLast: false, losesOldAccess: false),
                  DamagedVault(number: 2, savedMs: 100, lacksLast: true, losesOldAccess: true),
                ],
              ),
            ),
          ),
        ),
      ),
    );
    for (final text in ['native.incomplete', 'compare.lostVaults', 'compare.lostChanges', 'compare.lostAccess']) {
      expect(find.text(text), findsOneWidget);
    }
  });

  testWidgets('a password can be brought back without taking the name', (tester) async {
    await tester.pumpWidget(
      MaterialApp(
        home: Shell(
          capabilities: const Capabilities(),
          vaults: const [
            VaultState(
              id: 'home',
              number: 1,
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
            lockAfter: 1,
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
          child: const Compare(vault: 'home', file: [1]),
        ),
      ),
    );
    await tester.pumpAndSettle();
    final show = find.text('compare.showOne');
    expect(find.textContaining('earlier value'), findsNothing);
    await tester.ensureVisible(show);
    await tester.tap(show);
    await tester.pumpAndSettle();
    expect(find.textContaining('earlier value'), findsOneWidget);
    expect(find.textContaining('current value'), findsOneWidget);
    await tester.pump(const Duration(seconds: 10));
    expect(find.textContaining('earlier value'), findsNothing);
    expect(find.textContaining('current value'), findsNothing);
    final password = find.text('field.password');
    await tester.ensureVisible(password);
    await tester.tap(password);
    await tester.pumpAndSettle();
    final save = find.text('compare.save');
    await tester.ensureVisible(save);
    await tester.pumpAndSettle();
    await tester.tap(save);
    await tester.pumpAndSettle();
    expect(api.saved!.single.entry, 'one');
    expect(api.saved!.single.fields, [1]);
    expect(find.text('compare.savedTo'), findsOneWidget);
  });
}
