import 'channel.dart';

/// Optional host integrations. Availability of an enrolled biometric is checked separately.
class Capabilities {
  const Capabilities({
    this.biometrics = false,
    this.camera = false,
    this.printing = false,
    this.screenshotControl = false,
    this.screenLock = false,
    this.androidAutofill = false,
  });

  final bool biometrics;
  final bool camera;
  final bool printing;
  final bool screenshotControl;
  final bool screenLock;
  final bool androidAutofill;
}

typedef Host = ({String folder, String deviceName, Capabilities capabilities});

/// The host chooses a private folder excluded from OS backups. Never fall back to a new database elsewhere.
Future<Host> loadHost() async {
  final host = await channel.invokeMapMethod<String, Object?>('host');
  if (host
      case {
        'folder': final String folder,
        'deviceName': final String deviceName,
        'capabilities': final List<Object?> features,
      }
      when folder.isNotEmpty) {
    return (
      folder: folder,
      deviceName: deviceName,
      capabilities: Capabilities(
        biometrics: features.contains('biometrics'),
        camera: features.contains('camera'),
        printing: features.contains('printing'),
        screenshotControl: features.contains('screenshotControl'),
        screenLock: features.contains('screenLock'),
        androidAutofill: features.contains('androidAutofill'),
      ),
    );
  }
  throw StateError('Invalid host configuration');
}
