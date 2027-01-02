import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import 'entries.dart';
import 'follow.dart';
import 'look.dart';
import 'parts.dart';
import 'restore.dart';
import 'rust/dart.dart';
import 'rust/problem.dart';
import 'unlock.dart';

/// Shows what the state in Rust asks for. Nothing here decides whether a vault is open.
class App extends StatefulWidget {
  const App({super.key, required this.folder});

  final String folder;

  @override
  State<App> createState() => _AppState();
}

class _AppState extends State<App> with Follow {
  List<VaultState>? _vaults;
  Object? _problem;

  /// Of devices that count again after a restore, until the user has read them.
  List<String> _cameBack = const [];

  @override
  Future<void> read() async {
    List<VaultState>? now;
    Object? problem;
    try {
      await start(folder: widget.folder);
      now = await vaults();
    } catch (error) {
      problem = error;
    }
    if (!mounted) return;
    setState(() {
      _vaults = now;
      _problem = problem;
    });
  }

  Widget _page() {
    final problem = _problem;
    if (problem != null && problem != Problem.lostDatabase) return Failed(problem: problem, onRetry: refresh);
    if (_cameBack.isNotEmpty) {
      return CameBack(devices: _cameBack, onRead: () => setState(() => _cameBack = const []));
    }
    final vaults = _vaults;
    if (problem == null && vaults == null) return const Scaffold();
    return switch (vaults?.firstOrNull) {
      null => Restore(
        isLost: problem != null,
        onRestored: (restored) {
          if (mounted) setState(() => _cameBack = restored.cameBack);
        },
      ),
      VaultState(isOpen: false, :final id) => Unlock(vault: id),
      // Everything on the screen goes with the lock.
      VaultState(isOpen: true, :final id) => Entries(key: ValueKey(id), vault: id),
    };
  }

  @override
  Widget build(BuildContext context) {
    return MaterialApp(
      title: 'y3p',
      theme: look(Brightness.light),
      darkTheme: look(Brightness.dark),
      home: AnnotatedRegion(
        value: const SystemUiOverlayStyle(
          statusBarColor: Color(0x00000000),
          systemNavigationBarColor: Color(0x00000000),
        ),
        child: _page(),
      ),
    );
  }
}
