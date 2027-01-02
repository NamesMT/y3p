import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import 'src/app/app.dart';
import 'src/platform/host.dart';
import 'src/rust/frb_generated.dart';
import 'src/ui/tile.dart';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  await RustLib.init();
  addLicences();
  final host = await loadHost();
  LicenseRegistry.addLicense(_licenses);
  runApp(App(host: host));
}

/// What `scripts/licenses.mjs` has written: names between two lines, and then their text. Only read for its page.
Stream<LicenseEntry> _licenses() async* {
  final all = await rootBundle.loadString('assets/licenses.txt', cache: false);
  final parts = all.split('${'=' * 80}\n');
  for (var at = 1; at + 1 < parts.length; at += 2) {
    yield LicenseEntryWithLineBreaks(parts[at].trim().split('\n'), parts[at + 1].trim());
  }
}
