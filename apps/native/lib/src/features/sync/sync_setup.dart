import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../app/shell.dart';
import '../../rust/dart.dart';
import '../../rust/dart/sync.dart';
import '../../rust/problem.dart';
import '../../ui/parts.dart';
import '../../ui/texts.dart';
import 'sync.dart';
import 'sync_parts.dart';
import 'sync_texts.dart';

enum _SetupStep { where, details, auth, done }

/// Connects an unsynced vault to a y3p server or S3-compatible storage.
class SyncSetupPage extends StatefulWidget {
  const SyncSetupPage({super.key, required this.vault});

  final String vault;

  @override
  State<SyncSetupPage> createState() => _SyncSetupPageState();
}

class _SyncSetupPageState extends State<SyncSetupPage> with Try {
  List<ServerVaultOption> _like = const [];
  Safety? _safety;
  _SetupStep _step = _SetupStep.where;
  SyncPlaceKind _kind = SyncPlaceKind.server;
  String? _selectedLike;
  final _address = TextEditingController();
  final _invite = TextEditingController();
  S3Config _s3 = emptyS3();
  String? _wrong;
  bool _missingAddress = false;
  bool _missingInvite = false;
  ({String title, String text})? _failure;

  @override
  void initState() {
    super.initState();
    unawaited(_load());
  }

  Future<void> _load() async {
    try {
      final like = await serverVaultsForLike(excludeVault: widget.vault);
      final nowSafety = await safety(vault: widget.vault);
      if (!mounted) return;
      setState(() {
        _like = like;
        _safety = nowSafety;
        if (like.isNotEmpty) {
          _kind = SyncPlaceKind.sameServer;
          _selectedLike = like.first.id;
        }
      });
    } catch (_) {
      // Locked meanwhile.
    }
  }

  void _nextFromWhere() {
    setState(() {
      _failure = null;
      _wrong = null;
      _step = _kind == SyncPlaceKind.sameServer ? _SetupStep.auth : _SetupStep.details;
    });
  }

  void _nextFromDetails() {
    setState(() {
      _failure = null;
      _wrong = null;
      _missingAddress = false;
      _missingInvite = false;
    });
    if (_kind == SyncPlaceKind.s3) {
      final bad = s3SettingProblem(settings: _s3);
      if (bad != null) {
        setState(() => _wrong = bad);
        return;
      }
    } else {
      final address = _address.text.trim();
      final invite = _invite.text.trim();
      if (address.isEmpty || invite.isEmpty) {
        setState(() {
          _missingAddress = address.isEmpty;
          _missingInvite = invite.isEmpty;
        });
        return;
      }
      if (!isValidSyncAddress(address: address)) {
        setState(() => _wrong = 'server');
        return;
      }
    }
    setState(() => _step = _SetupStep.auth);
  }

  Future<void> _connect(SyncAuth auth) => attempt(() async {
    setState(() => _failure = null);
    final place = switch (_kind) {
      SyncPlaceKind.sameServer => SyncPlaceInput(kind: SyncPlaceKind.sameServer, otherVault: _selectedLike),
      SyncPlaceKind.server => SyncPlaceInput(
        kind: SyncPlaceKind.server,
        address: _address.text.trim(),
        invite: _invite.text.trim(),
      ),
      SyncPlaceKind.s3 => SyncPlaceInput(kind: SyncPlaceKind.s3, s3: _s3),
    };
    final storage = _kind == SyncPlaceKind.s3 ? SyncStorageKind.s3 : SyncStorageKind.server;
    try {
      final outcome = await connectSync(vault: widget.vault, place: place, auth: auth);
      if (!mounted) return;
      if (outcome.kind == SyncOutcomeKind.ask) {
        await Navigator.of(context)
            .push(MaterialPageRoute<void>(builder: (_) => SyncQuestionPage(vault: widget.vault)));
        if (!mounted) return;
      }
      setState(() => _step = _SetupStep.done);
    } on Problem catch (error) {
      if (error != Problem.wrongCredential && error != Problem.tooSoon) {
        if (mounted) setState(() => _failure = failureText(error, storage));
      }
      rethrow;
    }
  });

  @override
  void dispose() {
    _address.dispose();
    _invite.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final vaultState = Shell.of(context).vault(widget.vault);
    if (vaultState == null) return const Scaffold();
    final vaultName = isolated(nameOf(vaultState));
    final storage = _kind == SyncPlaceKind.s3 ? SyncStorageKind.s3 : SyncStorageKind.server;
    final notBackedUp = _safety == null || !_safety!.hasKit || _safety!.backupMs == null;
    void leave() => Navigator.of(context).pop();
    return switch (_step) {
      _SetupStep.where => FormPage(
        title: t('syncSetup.syncVault'),
        step: t('sync.context', {'vault': vaultName}),
        onBack: leave,
        children: [
          Text(t('syncSetup.syncAbout')),
          RadioGroup<SyncPlaceKind>(
            groupValue: _kind,
            onChanged: (value) {
              if (value != null) setState(() => _kind = value);
            },
            child: Column(
              children: [
                if (_like.isNotEmpty)
                  RadioListTile(
                    contentPadding: EdgeInsets.zero,
                    value: SyncPlaceKind.sameServer,
                    title: Text(t('syncSetup.sameServer')),
                    subtitle: Text(
                      t('syncSetup.sameServerHint', {'address': _like.first.address, 'name': _like.first.name}),
                    ),
                  ),
                RadioListTile(
                  contentPadding: EdgeInsets.zero,
                  value: SyncPlaceKind.server,
                  title: Text(t('syncSetup.aServer')),
                  subtitle: Text(t('syncSetup.aServerHint')),
                ),
                RadioListTile(
                  contentPadding: EdgeInsets.zero,
                  value: SyncPlaceKind.s3,
                  title: Text(t('sync.s3Storage')),
                  subtitle: Text(t('syncSetup.s3Hint')),
                ),
              ],
            ),
          ),
          FilledButton(onPressed: _nextFromWhere, child: Text(t('common.continue'))),
          TextButton(onPressed: leave, child: Text(t('common.cancel'))),
        ],
      ),
      _SetupStep.details => FormPage(
        title: t('syncSetup.connectTo', {'storage': storageKey(storage), 'cloud': ''}),
        step: t('sync.context', {'vault': vaultName}),
        onBack: () => setState(() => _step = _SetupStep.where),
        children: [
          if (_kind == SyncPlaceKind.s3) ...[
            Text(t('syncSetup.s3About')),
            S3Fields(
              value: _s3,
              wrong: _wrong,
              testVault: widget.vault,
              onChanged: (value) => setState(() {
                _s3 = value;
                _wrong = null;
              }),
            ),
          ] else ...[
            TextField(
              controller: _address,
              keyboardType: TextInputType.url,
              autocorrect: false,
              enableSuggestions: false,
              enableIMEPersonalizedLearning: false,
              decoration: InputDecoration(
                labelText: t('syncSetup.serverAddress'),
                hintText: 'https://',
                helperText: t('syncSetup.beginsHttps'),
                errorText: _missingAddress
                    ? t('syncSetup.typeAddress')
                    : _wrong == 'server'
                    ? t('syncSetup.wrongAddress')
                    : null,
                errorMaxLines: 3,
              ),
              onChanged: (_) => setState(() {
                _missingAddress = false;
                _wrong = null;
              }),
            ),
            PasswordField(
              controller: _invite,
              label: t('syncSetup.invite'),
              hint: t('syncSetup.inviteHint'),
              error: _missingInvite ? t('syncSetup.typeInvite') : null,
              onChanged: () => setState(() => _missingInvite = false),
              onSubmitted: _nextFromDetails,
            ),
          ],
          FilledButton(onPressed: _nextFromDetails, child: Text(t('common.continue'))),
        ],
      ),
      _SetupStep.auth => FormPage(
        title: t('syncSetup.connectTo', {'storage': storageKey(storage), 'cloud': ''}),
        step: t('sync.context', {'vault': vaultName}),
        onBack: isBusy
            ? null
            : () => setState(() => _step = _kind == SyncPlaceKind.sameServer ? _SetupStep.where : _SetupStep.details),
        children: [
          if (_failure case (:final title, :final text)) ProblemText.text(text, title: title),
          SyncAuthForm(
            vault: widget.vault,
            button: t('syncSetup.connect'),
            isBusy: isBusy,
            problem: _failure != null ? null : problem,
            onSubmit: _connect,
          ),
        ],
      ),
      _SetupStep.done => FormPage(
        title: t('syncSetup.connectedTitle'),
        step: t('sync.context', {'vault': vaultName}),
        onBack: leave,
        children: [
          Text(t('syncSetup.connected', {'vault': vaultName})),
          if (notBackedUp) Warning(title: t('syncSetup.noBackupTitle'), text: t('syncSetup.noBackup')),
          FilledButton(
            onPressed: () => Navigator.of(context).pushReplacement(
              MaterialPageRoute<void>(
                builder: (_) => AddDevicePage(vault: widget.vault, kind: storage),
              ),
            ),
            child: Text(t('syncSetup.addAnother')),
          ),
          OutlinedButton(onPressed: leave, child: Text(t('common.done'))),
        ],
      ),
    };
  }
}

enum _AgainStep { input, auth }

/// Reconnects a restored vault to an existing sync location without starting a fresh sync.
class ConnectAgainPage extends StatefulWidget {
  const ConnectAgainPage({super.key, required this.vault});

  final String vault;

  @override
  State<ConnectAgainPage> createState() => _ConnectAgainPageState();
}

class _ConnectAgainPageState extends State<ConnectAgainPage> with Try {
  _AgainStep _step = _AgainStep.input;
  JoinKind _kind = JoinKind.pairing;
  final _code = TextEditingController();
  final _password = TextEditingController();
  final _address = TextEditingController();
  S3Config _s3 = emptyS3();
  String? _wrong;
  bool _missingFirst = false;
  bool _missingSecond = false;
  ({String title, String text})? _failure;

  void _next() {
    setState(() {
      _wrong = null;
      _missingFirst = false;
      _missingSecond = false;
      _failure = null;
    });
    if (_kind == JoinKind.s3) {
      final bad = s3SettingProblem(settings: _s3);
      if (bad != null) {
        setState(() => _wrong = bad);
        return;
      }
    } else if (_kind == JoinKind.pairing) {
      if (_code.text.trim().isEmpty || _password.text.trim().isEmpty) {
        setState(() {
          _missingFirst = _code.text.trim().isEmpty;
          _missingSecond = _password.text.trim().isEmpty;
        });
        return;
      }
    } else {
      if (_address.text.trim().isEmpty || _code.text.trim().isEmpty) {
        setState(() {
          _missingFirst = _address.text.trim().isEmpty;
          _missingSecond = _code.text.trim().isEmpty;
        });
        return;
      }
      if (!isValidSyncAddress(address: _address.text.trim())) {
        setState(() => _wrong = 'address');
        return;
      }
    }
    setState(() => _step = _AgainStep.auth);
  }

  Future<void> _connect(SyncAuth auth) => attempt(() async {
    setState(() => _failure = null);
    final input = switch (_kind) {
      JoinKind.pairing => JoinInput(kind: JoinKind.pairing, code: _code.text.trim(), password: _password.text.trim()),
      JoinKind.serverCode => JoinInput(
        kind: JoinKind.serverCode,
        address: _address.text.trim(),
        code: _code.text.trim(),
      ),
      JoinKind.s3 => JoinInput(kind: JoinKind.s3, s3: _s3),
    };
    final storage = _kind == JoinKind.s3 ? SyncStorageKind.s3 : SyncStorageKind.server;
    try {
      final outcome = await connectAgain(vault: widget.vault, from: input, auth: auth);
      if (!mounted) return;
      if (outcome.kind == SyncOutcomeKind.ask) {
        await Navigator.of(context)
            .pushReplacement(MaterialPageRoute<void>(builder: (_) => SyncQuestionPage(vault: widget.vault)));
        return;
      }
      Navigator.of(context).pop();
    } on Problem catch (error) {
      if (error != Problem.wrongCredential && error != Problem.tooSoon && mounted) {
        setState(() => _failure = failureText(error, storage));
      }
      rethrow;
    }
  });

  @override
  void dispose() {
    _code.dispose();
    _password.dispose();
    _address.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final vaultState = Shell.of(context).vault(widget.vault);
    if (vaultState == null) return const Scaffold();
    final vaultName = isolated(nameOf(vaultState));
    void leave() => Navigator.of(context).pop();
    return switch (_step) {
      _AgainStep.input => FormPage(
        title: t('native.syncConnectAgain'),
        step: t('sync.context', {'vault': vaultName}),
        onBack: leave,
        children: [
          Text(t('native.syncConnectAgainAbout')),
          RadioGroup<JoinKind>(
            groupValue: _kind,
            onChanged: (value) {
              if (value != null) {
                setState(() {
                  _kind = value;
                  _wrong = null;
                  _missingFirst = false;
                  _missingSecond = false;
                });
              }
            },
            child: Column(
              children: [
                RadioListTile(
                  contentPadding: EdgeInsets.zero,
                  value: JoinKind.pairing,
                  title: Text(t('syncSetup.withDevice')),
                  subtitle: Text(t('syncSetup.withDeviceHint')),
                ),
                RadioListTile(
                  contentPadding: EdgeInsets.zero,
                  value: JoinKind.serverCode,
                  title: Text(t('syncSetup.onServer')),
                  subtitle: Text(t('syncSetup.onServerHint')),
                ),
                RadioListTile(
                  contentPadding: EdgeInsets.zero,
                  value: JoinKind.s3,
                  title: Text(t('syncSetup.inS3')),
                  subtitle: Text(t('syncSetup.inS3Hint')),
                ),
              ],
            ),
          ),
          if (_kind == JoinKind.pairing) ...[
            TextField(
              controller: _code,
              maxLines: 3,
              autocorrect: false,
              enableSuggestions: false,
              enableIMEPersonalizedLearning: false,
              decoration: InputDecoration(
                labelText: t('syncSetup.pairingCode'),
                helperText: t('syncSetup.pairingCodeHint'),
                errorText: _missingFirst ? t('syncSetup.pasteOrFile') : null,
              ),
              onChanged: (_) => setState(() => _missingFirst = false),
            ),
            NoCopy(
              child: TextField(
                controller: _password,
                contextMenuBuilder: pasteMenu,
                autocorrect: false,
                enableSuggestions: false,
                enableIMEPersonalizedLearning: false,
                decoration: InputDecoration(
                  labelText: t('syncSetup.pairingPassword'),
                  helperText: t('syncSetup.pairingPasswordHint'),
                  errorText: _missingSecond ? t('syncSetup.typePairingPassword') : null,
                ),
                onChanged: (_) => setState(() => _missingSecond = false),
                onSubmitted: (_) => _next(),
              ),
            ),
          ] else if (_kind == JoinKind.serverCode) ...[
            TextField(
              controller: _address,
              keyboardType: TextInputType.url,
              autocorrect: false,
              enableSuggestions: false,
              enableIMEPersonalizedLearning: false,
              decoration: InputDecoration(
                labelText: t('syncSetup.serverAddress'),
                hintText: 'https://',
                helperText: t('syncSetup.beginsHttps'),
                errorText: _missingFirst
                    ? t('syncSetup.typeAddress')
                    : _wrong == 'address'
                    ? t('syncSetup.wrongAddress')
                    : null,
                errorMaxLines: 3,
              ),
              onChanged: (_) => setState(() {
                _missingFirst = false;
                _wrong = null;
              }),
            ),
            PasswordField(
              controller: _code,
              label: t('syncSetup.deviceCode'),
              hint: t('syncSetup.deviceCodeHint'),
              error: _missingSecond ? t('syncSetup.typeDeviceCode') : null,
              onChanged: () => setState(() => _missingSecond = false),
              onSubmitted: _next,
            ),
          ] else
            S3Fields(
              value: _s3,
              wrong: _wrong,
              testVault: widget.vault,
              onChanged: (value) => setState(() {
                _s3 = value;
                _wrong = null;
              }),
            ),
          FilledButton(onPressed: _next, child: Text(t('common.continue'))),
        ],
      ),
      _AgainStep.auth => FormPage(
        title: t('native.syncConnectAgain'),
        step: t('sync.context', {'vault': vaultName}),
        onBack: isBusy ? null : () => setState(() => _step = _AgainStep.input),
        children: [
          if (_failure case (:final title, :final text)) ProblemText.text(text, title: title),
          SyncAuthForm(
            vault: widget.vault,
            button: t('syncSetup.connect'),
            isBusy: isBusy,
            problem: _failure != null ? null : problem,
            onSubmit: _connect,
          ),
        ],
      ),
    };
  }
}

enum _StopHow { here, everywhere, delete }

/// Stops syncing on this device, on all devices, or on all devices and deletes remote files.
class StopSyncPage extends StatefulWidget {
  const StopSyncPage({super.key, required this.vault, required this.kind, this.oldAddress});

  final String vault;
  final SyncStorageKind kind;
  final String? oldAddress;

  @override
  State<StopSyncPage> createState() => _StopSyncPageState();
}

class _StopSyncPageState extends State<StopSyncPage> with Try {
  _StopHow _how = _StopHow.here;
  bool _askAuth = false;
  String? _doneMessage;
  bool _notBackedUp = false;
  ({String title, String text})? _failure;

  @override
  void initState() {
    super.initState();
    safety(vault: widget.vault).then((now) {
      if (mounted) setState(() => _notBackedUp = !now.hasKit || now.backupMs == null);
    }, onError: (_) {});
  }

  Future<void> _stopHere() => attempt(() async {
    setState(() => _failure = null);
    await disconnectSync(vault: widget.vault);
    if (mounted) setState(() => _doneMessage = t('syncSetup.stoppedHere'));
  });

  Future<void> _stopAll(SyncAuth auth) => attempt(() async {
    setState(() => _failure = null);
    final deleteFiles = _how == _StopHow.delete;
    try {
      final result = await stopSyncEverywhere(vault: widget.vault, deleteFiles: deleteFiles, auth: auth);
      if (!mounted) return;
      if (!result.done) {
        final notDone = result.notDone;
        setState(() {
          _failure = notDone != null
              ? (outcomeMessage(notDone, widget.kind) ??
                    (
                      title: t('syncSetup.stillOn'),
                      text: widget.kind == SyncStorageKind.server
                          ? t('syncSetup.stopServer')
                          : t('syncSetup.stopStorage'),
                    ))
              : (title: t('syncSetup.stillOn'), text: t('errors.other'));
        });
        return;
      }
      setState(() {
        _doneMessage = result.left > 0
            ? t('syncSetup.stoppedExcept', {'number': result.left})
            : t('syncSetup.stoppedAll');
      });
    } on Problem catch (error) {
      if (error != Problem.wrongCredential && error != Problem.tooSoon && mounted) {
        setState(() {
          _failure = switch (error) {
            Problem.conflict => (
              title: t('syncSetup.stillOn'),
              text: widget.kind == SyncStorageKind.server
                  ? t('syncSetup.conflictServer')
                  : t('syncSetup.conflictStorage'),
            ),
            Problem.needsNewerVersion => (title: t('syncSetup.stillOn'), text: t('syncSetup.newerThere')),
            _ => failureText(error, widget.kind),
          };
        });
      }
      rethrow;
    }
  });

  @override
  Widget build(BuildContext context) {
    final vaultState = Shell.of(context).vault(widget.vault);
    final vaultName = vaultState == null ? '' : isolated(nameOf(vaultState));
    void leave() => Navigator.of(context).pop();
    if (_doneMessage case final done?) {
      return FormPage(
        title: t('sync.stop'),
        step: vaultName.isEmpty ? null : t('sync.context', {'vault': vaultName}),
        onBack: leave,
        children: [
          Warning(title: done, isQuiet: true),
          FilledButton(onPressed: leave, child: Text(t('common.done'))),
        ],
      );
    }
    if (_askAuth) {
      return FormPage(
        title: _how == _StopHow.delete ? t('syncSetup.stopAndDelete') : t('sync.stop'),
        step: vaultName.isEmpty ? null : t('sync.context', {'vault': vaultName}),
        onBack: isBusy ? null : () => setState(() => _askAuth = false),
        children: [
          if (_failure case (:final title, :final text)) ProblemText.text(text, title: title),
          SyncAuthForm(
            vault: widget.vault,
            button: _how == _StopHow.delete ? t('syncSetup.stopAndDelete') : t('sync.stop'),
            isBusy: isBusy,
            problem: _failure != null ? null : problem,
            onSubmit: _stopAll,
          ),
        ],
      );
    }
    return FormPage(
      title: t('sync.stop'),
      step: vaultName.isEmpty ? null : t('sync.context', {'vault': vaultName}),
      onBack: isBusy ? null : leave,
      children: [
        Text(t('syncSetup.stopAbout', {'vault': vaultName})),
        RadioGroup<_StopHow>(
          groupValue: _how,
          onChanged: (value) {
            if (value != null) setState(() => _how = value);
          },
          child: Column(
            children: [
              RadioListTile(
                contentPadding: EdgeInsets.zero,
                value: _StopHow.here,
                title: Text(t('syncSetup.stopHere')),
                subtitle: Text(t('syncSetup.stopHereHint')),
              ),
              if (widget.kind == SyncStorageKind.server)
                RadioListTile(
                  contentPadding: EdgeInsets.zero,
                  value: _StopHow.everywhere,
                  title: Text(t('syncSetup.stopAll')),
                  subtitle: Text(t('syncSetup.stopAllHint')),
                ),
              RadioListTile(
                contentPadding: EdgeInsets.zero,
                value: _StopHow.delete,
                title: Text(t('syncSetup.stopDelete')),
                subtitle: Text(t('syncSetup.stopDeleteHint')),
              ),
            ],
          ),
        ),
        if (_how == _StopHow.delete && _notBackedUp)
          Warning(title: t('syncSetup.noFileTitle'), text: t('syncSetup.noFileText', {'vault': vaultName})),
        if (_how == _StopHow.delete && widget.kind == SyncStorageKind.s3)
          Warning(title: t('syncSetup.uploadAgainTitle'), text: t('syncSetup.uploadAgain')),
        if (widget.oldAddress case final old?)
          Warning(title: t('syncSetup.oldStayTitle'), text: t('syncSetup.oldStay', {'vault': vaultName, 'old': old})),
        if (_failure case (:final title, :final text))
          ProblemText.text(text, title: title)
        else if (problem case final problem?)
          ProblemText(problem),
        BusyButton(
          text: _how == _StopHow.delete ? t('syncSetup.stopAndDelete') : t('sync.stop'),
          isBusy: isBusy,
          onPressed: _how == _StopHow.here ? _stopHere : () => setState(() => _askAuth = true),
        ),
        TextButton(onPressed: isBusy ? null : leave, child: Text(t('common.cancel'))),
      ],
    );
  }
}
