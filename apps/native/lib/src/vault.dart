import 'package:material_ui/material_ui.dart';

import 'entries.dart';

/// The pages of an open vault. They have a navigator of their own, so that a lock takes all of them away.
class OpenVault extends StatefulWidget {
  const OpenVault({super.key, required this.vault});

  final String vault;

  @override
  State<OpenVault> createState() => _OpenVaultState();
}

class _OpenVaultState extends State<OpenVault> {
  final _pages = GlobalKey<NavigatorState>();

  @override
  Widget build(BuildContext context) => NavigatorPopHandler<void>(
    onPopWithResult: (_) => _pages.currentState?.maybePop(),
    child: Navigator(
      key: _pages,
      onGenerateRoute: (_) => MaterialPageRoute<void>(builder: (_) => Entries(vault: widget.vault)),
    ),
  );
}
