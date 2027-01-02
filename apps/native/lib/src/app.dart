import 'dart:async';

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import 'entries.dart';
import 'look.dart';
import 'restore.dart';
import 'rust/dart.dart';
import 'unlock.dart';

/// Shows what the state in Rust asks for. Nothing here decides whether a vault is open.
class App extends StatefulWidget {
  const App({super.key, required this.vaults});

  final List<VaultState> vaults;

  @override
  State<App> createState() => _AppState();
}

class _AppState extends State<App> {
  late List<VaultState> _vaults = widget.vaults;
  StreamSubscription<void>? _changes;

  @override
  void initState() {
    super.initState();
    unawaited(_follow());
  }

  Future<void> _follow() async {
    _changes = (await watch()).listen((_) => _look());
    // Something can have changed before that.
    await _look();
  }

  Future<void> _look() async {
    final now = await vaults();
    if (mounted) setState(() => _vaults = now);
  }

  @override
  void dispose() {
    unawaited(_changes?.cancel());
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final vault = _vaults.firstOrNull;
    return MaterialApp(
      title: 'y3p',
      theme: look(Brightness.light),
      darkTheme: look(Brightness.dark),
      home: AnnotatedRegion(
        value: const SystemUiOverlayStyle(
          statusBarColor: Color(0x00000000),
          systemNavigationBarColor: Color(0x00000000),
        ),
        child: switch (vault) {
          null => const Restore(),
          VaultState(isOpen: false) => Unlock(vault: vault.id),
          // Everything on the screen goes with the lock.
          VaultState(isOpen: true) => Entries(key: ValueKey(vault.id), vault: vault.id),
        },
      ),
    );
  }
}
