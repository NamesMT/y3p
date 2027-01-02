import 'package:material_ui/material_ui.dart';
import 'package:y3p/src/app/shell.dart';
import 'package:y3p/src/platform/host.dart';
import 'package:y3p/src/rust/dart.dart';
import 'package:y3p/src/rust/settings.dart';
import 'package:y3p/src/ui/look.dart';

Widget testShell(Widget child, {Capabilities capabilities = const Capabilities()}) => MaterialApp(
  theme: look('calm', Brightness.light),
  home: Shell(
    capabilities: capabilities,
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
