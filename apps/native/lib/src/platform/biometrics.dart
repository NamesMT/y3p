import 'channel.dart';

enum Finger {
  done,

  /// The user closed the question, or the finger was not known.
  no,

  /// Only the password opens the vault now.
  over,
  failed,
}

Future<Finger> _finger(String method, Object arguments) async {
  final answer = await channel.invokeMethod<String>(method, arguments);
  return Finger.values.byName(answer!.toLowerCase());
}

/// Whether this phone has a fingerprint or face that is good enough.
Future<bool> hasFinger() async => await channel.invokeMethod<bool>('hasFinger') ?? false;

/// After `startFingerprint`.
Future<Finger> addFinger(String vault) => _finger('addFinger', vault);

Future<Finger> unlockWithFinger(String vault, String title) => _finger('unlock', {'vault': vault, 'title': title});

Future<void> forgetFinger(String vault) => channel.invokeMethod('forgetFinger', vault);
