import 'dart:async';

import 'package:material_ui/material_ui.dart';

import 'follow.dart';
import 'kit.dart';
import 'look.dart';
import 'parts.dart';
import 'password.dart';
import 'rust/dart.dart';
import 'rust/dart/keys.dart';
import 'rust/dart/settings.dart';
import 'rust/problem.dart';
import 'rust/settings.dart';
import 'shell.dart';
import 'start.dart';
import 'system.dart';
import 'texts.dart';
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

class _AppState extends State<App> with Follow, WidgetsBindingObserver {
  List<VaultState>? _vaults;
  Settings? _settings;
  Object? _problem;

  /// The vault on the screen
  String? _current;

  /// The user makes or restores one more.
  bool _isAdding = false;

  /// Of devices that count again after a restore, until the user has read them.
  List<String> _cameBack = const [];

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
    Object? problem;
    try {
      await start(folder: widget.folder);
      chosen = await settings();
      now = [
        for (final vault in await vaults())
          if (vault.removedMs == null) vault,
      ];
    } catch (error) {
      problem = error;
    }
    final allow = chosen?.allowScreenshots ?? false;
    if (allow != _settings?.allowScreenshots) await allowScreenshots(allow);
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
      _settings = chosen;
      _problem = problem;
      if (now == null) {
        _newPassword = null;
        _forgotten = null;
        _cameBack = const [];
        return;
      }
      bool isOpen(String id) => now!.any((vault) => vault.id == id && vault.isOpen);
      if (!now.any((vault) => vault.id == _current)) {
        _current = (now.where((vault) => vault.isOpen).firstOrNull ?? now.firstOrNull)?.id;
      }
      // Once it is locked, the user types it again.
      if (_newPassword case (final id, _) when !isOpen(id)) _newPassword = null;
      if (_current case final current? when !isOpen(current)) _cameBack = const [];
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
    if (problem != null && problem != Problem.lostDatabase) return Failed(problem: problem, onRetry: refresh);
    final vaults = _vaults;
    if (problem == null && vaults == null) return const Scaffold();
    final current = vaults?.where((vault) => vault.id == _current).firstOrNull;
    if (current == null || _isAdding) {
      return Start(
        isLost: problem != null,
        isFirst: vaults?.isEmpty ?? true,
        deviceName: widget.deviceName,
        onDone: (id, password) {
          _newPassword = (id, password);
          _show(id);
          unawaited(refresh());
        },
        onRestored: (restored, kit) {
          _show(restored.vault);
          unawaited(refresh());
          setState(() {
            _cameBack = restored.cameBack;
            if (kit != null) _forgotten = (restored.vault, kit);
          });
        },
        onBack: _isAdding ? () => setState(() => _isAdding = false) : null,
      );
    }
    final VaultState(:id, :isOpen) = current;
    if (!isOpen) return Unlock(key: ValueKey(id), vault: current);
    if (_recovering == id) return const Scaffold();
    if (_cameBack.isNotEmpty) {
      return CameBack(devices: _cameBack, onRead: () => setState(() => _cameBack = const []));
    }
    if (_newPassword case (final created, final password) when created == id) {
      return KitSteps(vault: id, password: password, onDone: () => setState(() => _newPassword = null));
    }
    if (_forgotten case (final forgotten, final kit) when forgotten == id) {
      return SetPassword(vault: id, kit: kit, onDone: () => setState(() => _forgotten = null));
    }
    // Everything on the screen goes with the lock.
    return OpenVault(key: ValueKey(id), vault: id);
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
                settings: settings,
                deviceName: widget.deviceName,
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
