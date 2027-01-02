import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../features/backup/kit.dart';
import '../features/backup/recovery.dart';
import '../features/vault/password.dart';
import '../features/vault/unlock.dart';
import '../features/vault/vault.dart';
import '../platform/host.dart';
import '../platform/integrations.dart';
import '../rust/dart.dart';
import '../rust/dart/keys.dart';
import '../rust/dart/safety.dart';
import '../rust/dart/settings.dart';
import '../rust/problem.dart';
import '../rust/settings.dart';
import '../ui/look.dart';
import '../ui/parts.dart';
import '../ui/texts.dart';
import 'follow.dart';
import 'shell.dart';
import 'start.dart';

/// Shows what the state in Rust asks for. Nothing here decides whether a vault is open.
class App extends StatefulWidget {
  const App({super.key, required this.host});

  final Host host;

  @override
  State<App> createState() => _AppState();
}

class _AppState extends State<App> with Follow, WidgetsBindingObserver {
  List<VaultState>? _vaults;
  Settings? _settings;
  Object? _problem;

  /// The vault on the screen
  String? _current;

  /// The user makes or restores one more.
  bool _isAdding = false;

  Reading? _reading;
  List<int>? _compare;

  /// Of a vault that is made now, until its kit is saved or skipped.
  (String, String)? _newPassword;
  String? _recovering;

  /// The vault and the kit that opened it, until there is a new password.
  (String, String)? _forgotten;
  Timer? _touched;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    super.dispose();
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    if (state == AppLifecycleState.resumed) unawaited(refresh());
  }

  @override
  void didChangeLocales(List<Locale>? locales) => unawaited(refresh());

  @override
  Future<void> read() async {
    List<VaultState>? now;
    Settings? chosen;
    Reading? backup;
    Object? problem;
    try {
      await start(folder: widget.host.folder);
      chosen = await settings();
      backup = await reading();
      now = [
        for (final vault in await vaults())
          if (vault.removedMs == null) vault,
      ];
    } catch (error) {
      problem = error;
    }
    final allow = chosen?.allowScreenshots ?? false;
    if (widget.host.capabilities.screenshotControl && allow != _settings?.allowScreenshots) {
      await allowScreenshots(allow);
    }
    final wanted = chosen?.language;
    final language = languages.containsKey(wanted)
        ? wanted!
        : languageFor(WidgetsBinding.instance.platformDispatcher.locales);
    if (language != _language) {
      await useLanguage(language);
      unawaited(keepLanguage(languages.containsKey(wanted) ? wanted : null));
    }
    if (!mounted) return;
    setState(() {
      _language = language;
      _vaults = now;
      _reading = backup;
      _settings = chosen;
      _problem = problem;
      if (now == null) {
        _newPassword = null;
        _forgotten = null;
        return;
      }
      bool isOpen(String id) => now!.any((vault) => vault.id == id && vault.isOpen);
      if (!now.any((vault) => vault.id == _current)) {
        _current = (now.where((vault) => vault.isOpen).firstOrNull ?? now.firstOrNull)?.id;
      }
      // Once it is locked, the user types it again.
      if (_newPassword case (final id, _) when !isOpen(id)) _newPassword = null;
      if (_forgotten case (final id, _) when !isOpen(id)) _forgotten = null;
    });
  }

  String? _language;

  /// The vaults stay open while somebody uses them. Many touches come at once.
  void _touch() {
    if (_touched?.isActive ?? false) return;
    touch();
    _touched = Timer(const Duration(seconds: 2), () {});
  }

  void _show(String vault) => setState(() {
    _compare = null;
    _current = vault;
    _isAdding = false;
  });

  Future<void> _recover(String id, String kit) async {
    _recovering = id;
    try {
      await unlockWithKit(vault: id, kit: kit, password: '');
      _forgotten = (id, kit);
    } finally {
      _recovering = null;
      if (mounted) unawaited(refresh());
    }
  }

  Widget _page() {
    final problem = _problem;
    if (problem == Problem.damagedDatabase || problem == Problem.lostDatabase) {
      return DamagePage(problem: problem!, retry: refresh);
    }
    if (problem != null) return Failed(problem: problem, onRetry: refresh);
    if (_reading case final backup?) {
      return OpenVault(key: ValueKey(backup), vault: backup.vault, backup: backup);
    }
    final vaults = _vaults;
    if (vaults == null) return const Scaffold();
    final current = vaults.where((vault) => vault.id == _current).firstOrNull;
    if (current == null || _isAdding) {
      return Start(
        onCompare: (vault, file) {
          _show(vault);
          _compare = file;
        },
        isFirst: vaults.isEmpty,
        deviceName: widget.host.deviceName,
        onDone: (id, password) {
          _newPassword = (id, password);
          _show(id);
          unawaited(refresh());
        },
        onRestored: (restored, kit) {
          if (!restored.isSaved) return;
          _show(restored.vault);
          unawaited(refresh());
          setState(() {
            if (kit != null) _forgotten = (restored.vault, kit);
          });
        },
        onJoined: (id) {
          _show(id);
          unawaited(refresh());
        },
        onBack: _isAdding ? () => setState(() => _isAdding = false) : null,
      );
    }
    final VaultState(:id, :isOpen) = current;
    if (current.two != null) return ChooseState(key: ValueKey(id), vault: current);
    if (current.cameBack.isNotEmpty) {
      return CameBack(
        devices: current.cameBack,
        onRead: () => cameBackRead(vault: id),
      );
    }
    if (!isOpen) return Unlock(key: ValueKey(id), vault: current);
    if (_recovering == id) return const Scaffold();
    if (_newPassword case (final created, final password) when created == id) {
      return KitSteps(vault: id, password: password, onDone: () => setState(() => _newPassword = null));
    }
    if (_forgotten case (final forgotten, final kit) when forgotten == id) {
      return SetPassword(vault: id, kit: kit, onDone: () => setState(() => _forgotten = null));
    }
    // Everything on the screen goes with the lock.
    return OpenVault(
      key: ValueKey(id),
      vault: id,
      readOnly: current.isReadOnly,
      takeBackup: () {
        final file = _compare;
        _compare = null;
        return file;
      },
    );
  }

  @override
  Widget build(BuildContext context) {
    final settings = _settings;
    final design = settings?.look ?? 'calm';
    return MaterialApp(
      title: 'y3p',
      locale: locale,
      supportedLocales: [locale],
      localizationsDelegates: GlobalMaterialLocalizations.delegates,
      theme: look(design, Brightness.light),
      darkTheme: look(design, Brightness.dark),
      themeMode: switch (settings?.mode) {
        'light' => ThemeMode.light,
        'dark' => ThemeMode.dark,
        _ => ThemeMode.system,
      },
      builder: (context, page) => AnnotatedRegion(
        value: bars(Theme.of(context).brightness),
        child: settings == null
            ? page!
            : Shell(
                vaults: _vaults ?? const [],
                capabilities: widget.host.capabilities,
                settings: settings,
                deviceName: widget.host.deviceName,
                language: _language ?? 'en',
                choose: _show,
                addVault: () => setState(() => _isAdding = true),
                forgotPassword: _recover,
                child: Listener(
                  onPointerDown: (_) => _touch(),
                  onPointerSignal: (_) => _touch(),
                  behavior: HitTestBehavior.translucent,
                  child: page,
                ),
              ),
      ),
      home: _page(),
    );
  }
}
