import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:y3p/src/features/settings/settings.dart';
import 'package:y3p/src/features/transfer/import.dart';
import 'package:y3p/src/platform/guidance.dart';
import 'package:y3p/src/platform/host.dart';
import 'package:y3p/src/ui/texts.dart';

import 'test_shell.dart';

final _android = File('android/app/src/main/kotlin/app/y3p/MainActivity.kt').readAsStringSync();

Set<String> _matches(String text, RegExp pattern) => {for (final match in pattern.allMatches(text)) match[1]!};

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  const channel = MethodChannel('app.y3p/system');
  final messenger = TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
  setUp(() => useTexts('en', {}));
  tearDown(() => messenger.setMockMethodCallHandler(channel, null));

  test('an invalid host cannot silently select another database', () async {
    messenger.setMockMethodCallHandler(
      channel,
      (call) async => {'folder': '', 'deviceName': 'Test', 'capabilities': []},
    );
    await expectLater(loadHost(), throwsStateError);
  });

  test('every capability has a name of its own, and Android knows each of them', () async {
    final names = {
      'biometrics': (Capabilities c) => c.biometrics,
      'camera': (Capabilities c) => c.camera,
      'printing': (Capabilities c) => c.printing,
      'screenshotControl': (Capabilities c) => c.screenshotControl,
      'screenLock': (Capabilities c) => c.screenLock,
      'androidAutofill': (Capabilities c) => c.androidAutofill,
    };
    for (final name in names.keys) {
      messenger.setMockMethodCallHandler(
        channel,
        (call) async => {
          'folder': '/private/vaults',
          'deviceName': 'Test',
          'capabilities': [name],
        },
      );
      final Host(:capabilities) = await loadHost();
      expect(
        [
          for (final MapEntry(:key, :value) in names.entries)
            if (value(capabilities)) key,
        ],
        [name],
      );
    }
    expect(_matches(_android, RegExp(r'\badd\("(\w+)"\)')), names.keys.toSet());
    expect(_matches(_android, RegExp(r'"(\w+)" to ')), containsAll(['folder', 'deviceName', 'capabilities']));
  });

  test('Android answers every call of the shared code', () {
    final shared = [
      for (final file in Directory('lib/src/platform').listSync().whereType<File>()) file.readAsStringSync(),
    ].join();
    final calls = _matches(shared, RegExp(r"(?:invoke\w*(?:<[^(]*>)?|_finger)\(\s*'(\w+)'"));
    expect(calls, containsAll(['host', 'copy', 'unlock', 'openAutofillSettings', 'read']));
    expect(calls.difference(_matches(_android, RegExp(r'"(\w+)"(?=[^\n]*->)'))), isEmpty);
  });

  test('Android instructions stay on Android', () {
    addTearDown(() => debugDefaultTargetPlatformOverride = null);
    debugDefaultTargetPlatformOverride = TargetPlatform.android;
    expect(clipboardHint, 'native.clearLimits');
    expect(screenshotHint, 'native.screenshotsAbout');
    expect(biometricSetupHint, 'native.fingerNone');
    debugDefaultTargetPlatformOverride = TargetPlatform.linux;
    expect(clipboardHint, isNull);
    expect(screenshotHint, isNull);
    expect(biometricSetupHint, isNull);
  });

  for (final supported in [false, true]) {
    testWidgets('settings show only available integrations (supported: $supported)', (tester) async {
      final calls = <String>[];
      messenger.setMockMethodCallHandler(channel, (call) async {
        calls.add(call.method);
        if (call.method == 'host') {
          return {
            'folder': '/private/vaults',
            'deviceName': 'Test',
            'capabilities': supported
                ? ['biometrics', 'androidAutofill', 'screenLock', 'screenshotControl']
                : ['unknown'],
          };
        }
        if (call.method == 'hasFinger') return true;
        throw UnsupportedError(call.method);
      });
      final host = await loadHost();
      expect(host.folder, '/private/vaults');
      expect(host.deviceName, 'Test');
      await tester.pumpWidget(testShell(const SettingsPage(vault: 'home'), capabilities: host.capabilities));
      await tester.pumpAndSettle();
      expect(calls, ['host', if (supported) 'hasFinger']);
      for (final key in ['native.finger', 'native.autofillTitle', 'native.lockWithScreen', 'native.screenshots']) {
        expect(find.text(key), supported ? findsOneWidget : findsNothing, reason: key);
      }
      expect(find.text('common.changePassword'), findsOneWidget);
    });

    testWidgets('a camera is optional for import (supported: $supported)', (tester) async {
      await tester.pumpWidget(
        testShell(
          const ImportPage(vault: 'home'),
          capabilities: Capabilities(camera: supported),
        ),
      );
      expect(find.text('scan.codesTitle'), supported ? findsOneWidget : findsNothing);
      expect(find.text('form.openPicture'), findsOneWidget);
      expect(find.text('scan.readLink'), findsOneWidget);
    });
  }
}
