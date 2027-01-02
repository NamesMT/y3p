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
  runApp(App(folder: folder, deviceName: deviceName));
}
