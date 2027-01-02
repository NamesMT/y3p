import 'package:material_ui/material_ui.dart';

import '../platform/host.dart';
import '../rust/dart.dart';
import '../rust/settings.dart';
import '../ui/texts.dart';

/// What the pages of the app share, and may ask of it. It is above all of them.
class Shell extends InheritedWidget {
  const Shell({
    super.key,
    required this.vaults,
    required this.capabilities,
    required this.settings,
    required this.deviceName,
    required this.language,
    required this.choose,
    required this.addVault,
    required this.forgotPassword,
    required super.child,
  });

  /// Without those that were removed
  final List<VaultState> vaults;
  final Capabilities capabilities;
  final Settings settings;
  final String deviceName;

  /// Of now. What is drawn changes with it.
  final String language;

  /// Shows another vault.
  final ValueChanged<String> choose;

  /// Goes to the steps for one more vault.
  final VoidCallback addVault;

  /// The vault is being opened with this kit: then the user should choose a new password.
  final Future<void> Function(String vault, String kit) forgotPassword;

  /// Fixed at startup, so this can also be read in initState.
  static Capabilities capabilitiesOf(BuildContext context) =>
      context.getInheritedWidgetOfExactType<Shell>()!.capabilities;

  static Shell of(BuildContext context) => context.dependOnInheritedWidgetOfExactType<Shell>()!;

  VaultState? vault(String id) => vaults.where((vault) => vault.id == id).firstOrNull;

  @override
  bool updateShouldNotify(Shell old) => old.vaults != vaults || old.settings != settings || old.language != language;
}

/// Its name, or "Vault 01" while that is not known.
String nameOf(VaultState vault) =>
    vault.name ?? t('vault.unnamed', {'number': vault.number.toString().padLeft(2, '0')});
