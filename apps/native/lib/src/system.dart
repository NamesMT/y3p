import 'package:flutter/services.dart';

const _system = MethodChannel('app.y3p/system');

/// The file that the user chooses, or nothing.
Future<Uint8List?> openFile() => _system.invokeMethod<Uint8List>('open');

/// The user chooses where a new file goes. Gives its place for [writeFile], or nothing.
Future<String?> createFile(String name) => _system.invokeMethod<String>('create', name);

/// Gives what can be read there afterwards.
Future<Uint8List> writeFile(String place, Uint8List bytes) async =>
    (await _system.invokeMethod<Uint8List>('write', {'file': place, 'bytes': bytes}))!;

enum Secret { code, password, token, notes }

/// Never comes through here as text.
Future<void> copySecret(String vault, String entry, Secret what) =>
    _system.invokeMethod('copy', {'vault': vault, 'entry': entry, 'what': what.name.toUpperCase()});

Future<void> copyRecoveryCode(String vault, String entry, String code) =>
    _system.invokeMethod('copyRecoveryCode', {'vault': vault, 'entry': entry, 'code': code});

/// The password in a form that is not saved.
Future<void> copyFromDraft(String vault, String draft) =>
    _system.invokeMethod('copyFromDraft', {'vault': vault, 'draft': draft});

/// Copies sensitive text (such as a pairing or update code) through Kotlin's auto-clearing clipboard.
Future<void> copySensitiveText(String text) => _system.invokeMethod('copyText', text);

/// What the user has chosen, for the parts in Kotlin. Nothing: that of the phone.
Future<void> keepLanguage(String? language) => _system.invokeMethod('language', language);

Future<void> allowScreenshots(bool allow) => _system.invokeMethod('screenshots', allow);

enum Finger {
  done,

  /// The user closed the question, or the finger was not known.
  no,

  /// Only the password opens the vault now.
  over,
  failed,
}

Future<Finger> _finger(String method, Object arguments) async {
  final answer = await _system.invokeMethod<String>(method, arguments);
  return Finger.values.byName(answer!.toLowerCase());
}

/// Whether this phone has a fingerprint or face that is good enough.
Future<bool> hasFinger() async => await _system.invokeMethod<bool>('hasFinger') ?? false;

/// After `startFingerprint`.
Future<Finger> addFinger(String vault) => _finger('addFinger', vault);

Future<Finger> unlockWithFinger(String vault, String title) => _finger('unlock', {'vault': vault, 'title': title});

Future<void> forgetFinger(String vault) => _system.invokeMethod('forgetFinger', vault);

/// Android asks for the printer. The kit goes nowhere else.
Future<void> printKit({
  required String title,
  required List<String> texts,
  required String code,
  required Uint8List squares,
  required int size,
}) => _system.invokeMethod('print', {'title': title, 'texts': texts, 'code': code, 'squares': squares, 'size': size});

/// Only the isolated reader decodes the selected document.
Future<String?> pickDocument() => _system.invokeMethod<String>('pick');

Future<String?> readSource(
  int token,
  String source, {
  String? file,
  String? links,
  String? password,
  bool again = false,
}) => _system.invokeMethod<String>('read', {
  'token': token,
  'source': source,
  'file': file,
  'links': links,
  'password': password,
  'again': again,
});

Future<void> stopReading(int token) => _system.invokeMethod<void>('stop', token);

Future<void> writePlain(int token, String file) =>
    _system.invokeMethod<Uint8List>('plain', {'token': token, 'file': file});

Future<bool> openAutofillSettings() async => await _system.invokeMethod<bool>('openAutofillSettings') ?? false;
