import 'package:material_ui/material_ui.dart';

import 'follow.dart';
import 'kit.dart';
import 'look.dart';
import 'parts.dart';
import 'rust/dart.dart';
import 'rust/problem.dart';
import 'start.dart';
import 'unlock.dart';
import 'vault.dart';

/// Shows what the state in Rust asks for. Nothing here decides whether a vault is open.
class App extends StatefulWidget {
  const App({super.key, required this.folder, required this.deviceName});

  final String folder;
  final String deviceName;

  @override
  State<App> createState() => _AppState();
}

class _AppState extends State<App> with Follow {
  List<VaultState>? _vaults;
  Object? _problem;

  /// Of devices that count again after a restore, until the user has read them.
  List<String> _cameBack = const [];

  /// Of a vault that is made now, until its kit is saved or skipped.
  String? _newPassword;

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
      // Once it is locked, the user types it again.
      if (now?.firstOrNull?.isOpen == false) _newPassword = null;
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
      null => Start(
        isLost: problem != null,
        deviceName: widget.deviceName,
        onCreating: (password) => _newPassword = password,
        onRestored: (restored) {
          if (mounted) setState(() => _cameBack = restored.cameBack);
        },
      ),
      VaultState(isOpen: false, :final id) => Unlock(vault: id),
      VaultState(isOpen: true, :final id) when _newPassword != null => KitSteps(
        vault: id,
        password: _newPassword,
        onDone: () => setState(() => _newPassword = null),
      ),
      // Everything on the screen goes with the lock.
      VaultState(isOpen: true, :final id) => OpenVault(key: ValueKey(id), vault: id),
    };
  }

  @override
  Widget build(BuildContext context) {
    return MaterialApp(
      title: 'y3p',
      theme: look(Brightness.light),
      darkTheme: look(Brightness.dark),
      builder: (context, page) => AnnotatedRegion(value: bars(Theme.of(context).brightness), child: page!),
      home: _page(),
    );
  }
}
