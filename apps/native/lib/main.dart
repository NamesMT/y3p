import 'package:flutter/widgets.dart';

import 'src/app.dart';
import 'src/rust/frb_generated.dart';

/// Android gives the folder for the database, which its backups leave out.
Future<void> main(List<String> args) async {
  WidgetsFlutterBinding.ensureInitialized();
  await RustLib.init();
  runApp(App(folder: args.single));
}
