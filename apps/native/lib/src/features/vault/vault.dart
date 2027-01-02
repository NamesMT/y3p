import 'package:material_ui/material_ui.dart';

import '../../rust/dart/safety.dart';
import '../backup/compare.dart';
import '../entries/entries.dart';

/// The pages of an open vault. They have a navigator of their own, so that a lock takes all of them away.
class OpenVault extends StatefulWidget {
  const OpenVault({super.key, required this.vault, this.backup, this.takeBackup, this.readOnly = false});

  final String vault;
  final Reading? backup;
  final List<int>? Function()? takeBackup;
  final bool readOnly;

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
      onGenerateInitialRoutes: (_, _) => [
        MaterialPageRoute<void>(
          builder: (_) =>
              Entries(vault: widget.vault, backup: widget.backup, readOnly: widget.readOnly || widget.backup != null),
        ),
        if (widget.takeBackup?.call() case final file?)
          MaterialPageRoute<void>(
            builder: (_) => Compare(vault: widget.vault, file: file),
          ),
      ],
    ),
  );
}
