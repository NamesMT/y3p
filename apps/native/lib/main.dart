import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import 'src/app.dart';
import 'src/rust/frb_generated.dart';
import 'src/tile.dart';

/// Android gives the folder for the database, which its backups leave out, and the name of the device.
Future<void> main(List<String> args) async {
  WidgetsFlutterBinding.ensureInitialized();
  await RustLib.init();
  addLicences();
  final [folder, deviceName] = args;
  LicenseRegistry.addLicense(_licenses);
  runApp(App(folder: folder, deviceName: deviceName));
}

/// What `scripts/licenses.mjs` has written: names between two lines, and then their text. Only read for its page.
Stream<LicenseEntry> _licenses() async* {
  final all = await rootBundle.loadString('assets/licenses.txt', cache: false);
  final parts = all.split('${'=' * 80}\n');
  for (var at = 1; at + 1 < parts.length; at += 2) {
    yield LicenseEntryWithLineBreaks(parts[at].trim().split('\n'), parts[at + 1].trim());
  }
}
