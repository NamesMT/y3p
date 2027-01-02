import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../app/shell.dart';
import '../../rust/dart/sync.dart';
import '../../rust/problem.dart';
import '../../ui/parts.dart';
import '../../ui/seconds.dart';
import '../../ui/texts.dart';
import 'sync.dart';
import 'sync_parts.dart';
import 'sync_texts.dart';

enum _MoveWhat { other, key, address, give, code }

enum _MoveStep { what, placeWhere, placeDetails, key, address, code, preview, auth }

/// Moves a vault to another storage, rotates S3 key or server address, or follows an update code.
class MoveSyncPage extends StatefulWidget {
  const MoveSyncPage({
    super.key,
    required this.vault,
    required this.kind,
    required this.address,
    this.isMoving = false,
    this.startsWithCode = false,
  });

  final String vault;
  final SyncStorageKind kind;
  final String address;
  final bool isMoving;
  final bool startsWithCode;

  @override
  State<MoveSyncPage> createState() => _MoveSyncPageState();
}

class _MoveSyncPageState extends State<MoveSyncPage> with Try {
  late _MoveWhat _what = widget.isMoving ? _MoveWhat.give : _MoveWhat.other;
  late _MoveStep _step = widget.startsWithCode ? _MoveStep.code : _MoveStep.what;
  List<ServerVaultOption> _like = const [];
  SyncPlaceKind _placeKind = SyncPlaceKind.server;
  String? _selectedLike;
  final _serverAddress = TextEditingController();
  final _invite = TextEditingController();
  S3Config _s3 = emptyS3();
  final _keyId = TextEditingController();
  final _secret = TextEditingController();
  final _newAddress = TextEditingController();
  final _code = TextEditingController();
  final _codePassword = TextEditingController();
  String? _wrong;
  bool _missingFirst = false;
  bool _missingSecond = false;
  ({String title, String text})? _failure;
  SyncUpdatePreview? _preview;
  int? _updateToken;

  @override
  void initState() {
    super.initState();
    unawaited(_loadLike());
  }

  Future<void> _loadLike() async {
    try {
      final like = await serverVaultsForLike(excludeVault: widget.vault);
      if (!mounted) return;
      setState(() {
        _like = like;
        if (like.isNotEmpty) {
          _placeKind = SyncPlaceKind.sameServer;
          _selectedLike = like.first.id;
        }
      });
    } catch (_) {}
  }

  void _clearUpdateToken() {
    final token = _updateToken;
    _updateToken = null;
    _preview = null;
    if (token != null) unawaited(cancelUpdateCode(token: token));
  }

  void _backToWhat() {
    _clearUpdateToken();
    setState(() {
      _failure = null;
      _wrong = null;
      _missingFirst = false;
      _missingSecond = false;
      _step = _MoveStep.what;
    });
  }

  void _nextFromWhat() {
    if (_what == _MoveWhat.give) {
      unawaited(
        Navigator.of(context).push(
          MaterialPageRoute<void>(
            builder: (_) => UpdateCodesPage(vault: widget.vault, kind: widget.kind),
          ),
        ),
      );
      return;
    }
    setState(() {
      _failure = null;
      _wrong = null;
      _missingFirst = false;
      _missingSecond = false;
      _step = switch (_what) {
        _MoveWhat.other => _MoveStep.placeWhere,
        _MoveWhat.key => _MoveStep.key,
        _MoveWhat.address => _MoveStep.address,
        _MoveWhat.code => _MoveStep.code,
        _MoveWhat.give => _MoveStep.what,
      };
    });
  }

  Future<void> _readCode() => attempt(() async {
    final code = _code.text.trim();
    final password = _codePassword.text.trim();
    if (code.isEmpty || password.isEmpty) {
      setState(() {
        _missingFirst = code.isEmpty;
        _missingSecond = password.isEmpty;
      });
      return;
    }
    setState(() {
      _failure = null;
      _wrong = null;
    });
    _clearUpdateToken();
    try {
      final preview = await readUpdateCode(vault: widget.vault, code: code, password: password);
      if (!mounted) {
        unawaited(cancelUpdateCode(token: preview.token));
        return;
      }
      setState(() {
        _preview = preview;
        _updateToken = preview.token;
        _step = _MoveStep.preview;
      });
    } on Problem catch (error) {
      if (!mounted) return;
      setState(() {
        if (error == Problem.wrongCredential || error == Problem.code || error == Problem.typingMistake) {
          _wrong = 'code';
        } else if (error == Problem.damaged ||
            error == Problem.unknownFormat ||
            error == Problem.invalidContents ||
            error == Problem.wrongCodeKind) {
          _failure = (title: t('syncSetup.notWholeUpdateTitle'), text: t('syncSetup.notWholeUpdate'));
        } else if (error == Problem.needsNewerVersion) {
          _failure = (title: t('sync.update'), text: t('syncSetup.updateNewer'));
        } else if (error == Problem.wrongPlace) {
          _failure = (title: t('syncSetup.notWholeUpdateTitle'), text: t('syncSetup.updateOtherVault'));
        } else {
          _failure = failureText(error, widget.kind);
        }
      });
    }
  });

  Future<void> _follow() => attempt(() async {
    final token = _updateToken;
    final preview = _preview;
    if (token == null || preview == null) return;
    setState(() => _failure = null);
    try {
      final outcome = await followUpdateCode(vault: widget.vault, token: token);
      if (!mounted) return;
      if (outcome.kind == SyncOutcomeKind.ask) {
        _updateToken = null;
        await Navigator.of(context)
            .pushReplacement(MaterialPageRoute<void>(builder: (_) => SyncQuestionPage(vault: widget.vault)));
        return;
      }
      if (outcome.kind == SyncOutcomeKind.stopped) {
        setState(() => _failure = outcomeMessage(outcome, preview.kind));
        return;
      }
      _updateToken = null;
      final vaultState = Shell.of(context).vault(widget.vault);
      final vaultName = vaultState == null ? '' : isolated(nameOf(vaultState));
      ScaffoldMessenger.of(context)
          .showSnackBar(SnackBar(content: Text(t('syncSetup.followed', {'vault': vaultName}))));
      Navigator.of(context).pop();
    } on Problem catch (error) {
      if (error == Problem.notFound) {
        _updateToken = null;
      }
      if (mounted) setState(() => _failure = failureText(error, preview.kind));
    }
  });

  Future<void> _submitAuth(SyncAuth auth) => attempt(() async {
    setState(() => _failure = null);
    final navigator = Navigator.of(context);
    if (_what == _MoveWhat.other) {
      final place = switch (_placeKind) {
        SyncPlaceKind.sameServer => SyncPlaceInput(kind: SyncPlaceKind.sameServer, otherVault: _selectedLike),
        SyncPlaceKind.server => SyncPlaceInput(
          kind: SyncPlaceKind.server,
          address: _serverAddress.text.trim(),
          invite: _invite.text.trim(),
        ),
        SyncPlaceKind.s3 => SyncPlaceInput(kind: SyncPlaceKind.s3, s3: _s3),
      };
      final newKind = _placeKind == SyncPlaceKind.s3 ? SyncStorageKind.s3 : SyncStorageKind.server;
      try {
        final result = await moveSync(vault: widget.vault, place: place, auth: auth);
        if (!mounted) return;
        switch (result.kind) {
          case SyncMoveKind.moved:
            await navigator.pushReplacement(
              MaterialPageRoute<void>(
                builder: (_) => UpdateCodesPage(vault: widget.vault, kind: newKind, isDone: true),
              ),
            );
          case SyncMoveKind.same:
            setState(() => _failure = (title: t('syncSetup.sameTitle'), text: t('syncSetup.same')));
          case SyncMoveKind.notEmpty:
            setState(() => _failure = (title: t('syncSetup.notEmptyTitle'), text: t('syncSetup.notEmpty')));
          case SyncMoveKind.here:
            setState(
              () => _failure = result.problem != null
                  ? failureText(result.problem!, widget.kind)
                  : (title: t('syncSetup.oldProblemTitle'), text: t('syncSetup.oldProblem')),
            );
          case SyncMoveKind.notDone:
            setState(
              () => _failure = result.outcome != null
                  ? (outcomeMessage(result.outcome!, widget.kind) ??
                        (title: t('syncSetup.oldSilentTitle'), text: t('syncSetup.oldSilent')))
                  : (title: t('syncSetup.oldProblemTitle'), text: t('syncSetup.oldProblem')),
            );
        }
      } on Problem catch (error) {
        if (error != Problem.wrongCredential && error != Problem.tooSoon && mounted) {
          setState(() => _failure = failureText(error, newKind));
        }
        rethrow;
      }
      return;
    }
    final login = _what == _MoveWhat.key
        ? SyncLoginInput(kind: SyncLoginKind.s3, keyId: _keyId.text.trim(), secret: _secret.text)
        : SyncLoginInput(kind: SyncLoginKind.server, address: _newAddress.text.trim());
    try {
      await changeSyncLogin(vault: widget.vault, login: login, auth: auth);
      if (!mounted) return;
      await navigator.pushReplacement(
        MaterialPageRoute<void>(
          builder: (_) => UpdateCodesPage(vault: widget.vault, kind: widget.kind, isDone: true),
        ),
      );
    } on Problem catch (error) {
      if (error != Problem.wrongCredential && error != Problem.tooSoon && mounted) {
        setState(() => _failure = failureText(error, widget.kind));
      }
      rethrow;
    }
  });

  @override
  void dispose() {
    _clearUpdateToken();
    _serverAddress.dispose();
    _invite.dispose();
    _keyId.dispose();
    _secret.dispose();
    _newAddress.dispose();
    _code.dispose();
    _codePassword.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final vaultState = Shell.of(context).vault(widget.vault);
    if (vaultState == null) return const Scaffold();
    final vaultName = isolated(nameOf(vaultState));
    final ctx = t('sync.context', {'vault': vaultName});
    void leave() {
      _clearUpdateToken();
      Navigator.of(context).pop();
    }

    return switch (_step) {
      _MoveStep.what => FormPage(
        title: t('sync.move'),
        step: ctx,
        onBack: leave,
        children: [
          Rich('syncSetup.isAt', {'vault': vaultName, 'address': widget.address}),
          RadioGroup<_MoveWhat>(
            groupValue: _what,
            onChanged: (value) {
              if (value != null) setState(() => _what = value);
            },
            child: Column(
              children: [
                if (!widget.isMoving)
                  RadioListTile(
                    contentPadding: EdgeInsets.zero,
                    value: _MoveWhat.other,
                    title: Text(t('syncSetup.otherPlace')),
                    subtitle: Text(t('syncSetup.otherPlaceHint')),
                  ),
                if (widget.kind == SyncStorageKind.s3)
                  RadioListTile(
                    contentPadding: EdgeInsets.zero,
                    value: _MoveWhat.key,
                    title: Text(t('syncSetup.otherKey')),
                    subtitle: Text(t('syncSetup.otherKeyHint')),
                  )
                else if (widget.kind == SyncStorageKind.server)
                  RadioListTile(
                    contentPadding: EdgeInsets.zero,
                    value: _MoveWhat.address,
                    title: Text(t('syncSetup.otherAddress')),
                    subtitle: Text(t('syncSetup.otherAddressHint')),
                  ),
                RadioListTile(
                  contentPadding: EdgeInsets.zero,
                  value: _MoveWhat.give,
                  title: Text(t('syncSetup.giveCode')),
                  subtitle: Text(t('syncSetup.giveCodeHint')),
                ),
                RadioListTile(
                  contentPadding: EdgeInsets.zero,
                  value: _MoveWhat.code,
                  title: Text(t('syncSetup.haveCode')),
                  subtitle: Text(t('syncSetup.haveCodeHint')),
                ),
              ],
            ),
          ),
          if (widget.isMoving) Warning(title: t('syncSetup.notAgainTitle'), text: t('syncSetup.notAgain')),
          FilledButton(onPressed: _nextFromWhat, child: Text(t('common.continue'))),
          TextButton(onPressed: leave, child: Text(t('common.cancel'))),
        ],
      ),
      _MoveStep.placeWhere => FormPage(
        title: t('syncSetup.whereToMove'),
        step: ctx,
        onBack: _backToWhat,
        children: [
          Text(t('syncSetup.moveAbout', {'vault': vaultName, 'from': widget.address})),
          RadioGroup<SyncPlaceKind>(
            groupValue: _placeKind,
            onChanged: (value) {
              if (value != null) setState(() => _placeKind = value);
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
          FilledButton(
            onPressed: () => setState(
              () => _step = _placeKind == SyncPlaceKind.sameServer ? _MoveStep.auth : _MoveStep.placeDetails,
            ),
            child: Text(t('common.continue')),
          ),
        ],
      ),
      _MoveStep.placeDetails => FormPage(
        title: t('syncSetup.moveTo', {
          'storage': storageKey(_placeKind == SyncPlaceKind.s3 ? SyncStorageKind.s3 : SyncStorageKind.server),
          'cloud': '',
        }),
        step: ctx,
        onBack: () => setState(() => _step = _MoveStep.placeWhere),
        children: [
          if (_placeKind == SyncPlaceKind.s3) ...[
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
              controller: _serverAddress,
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
                    : _wrong == 'server'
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
              controller: _invite,
              label: t('syncSetup.invite'),
              hint: t('syncSetup.inviteHint'),
              error: _missingSecond ? t('syncSetup.typeInvite') : null,
              onChanged: () => setState(() => _missingSecond = false),
            ),
          ],
          FilledButton(
            onPressed: () {
              if (_placeKind == SyncPlaceKind.s3) {
                final bad = s3SettingProblem(settings: _s3);
                if (bad != null) return setState(() => _wrong = bad);
              } else {
                final address = _serverAddress.text.trim();
                final invite = _invite.text.trim();
                if (address.isEmpty || invite.isEmpty) {
                  return setState(() {
                    _missingFirst = address.isEmpty;
                    _missingSecond = invite.isEmpty;
                  });
                }
                if (!isValidSyncAddress(address: address)) return setState(() => _wrong = 'server');
              }
              setState(() {
                _failure = null;
                _step = _MoveStep.auth;
              });
            },
            child: Text(t('common.continue')),
          ),
        ],
      ),
      _MoveStep.key => FormPage(
        title: t('syncSetup.newKeyTitle'),
        step: ctx,
        onBack: _backToWhat,
        children: [
          Text(t('syncSetup.keyAbout')),
          TextField(
            controller: _keyId,
            autocorrect: false,
            enableSuggestions: false,
            enableIMEPersonalizedLearning: false,
            decoration: InputDecoration(
              labelText: t('syncSetup.keyId'),
              errorText: _missingFirst ? t('syncSetup.typeKeyId') : null,
            ),
            onChanged: (_) => setState(() => _missingFirst = false),
          ),
          PasswordField(
            controller: _secret,
            label: t('syncSetup.secretKey'),
            error: _missingSecond ? t('syncSetup.typeSecretKey') : null,
            onChanged: () => setState(() => _missingSecond = false),
          ),
          FilledButton(
            onPressed: () {
              if (_keyId.text.trim().isEmpty || _secret.text.isEmpty) {
                return setState(() {
                  _missingFirst = _keyId.text.trim().isEmpty;
                  _missingSecond = _secret.text.isEmpty;
                });
              }
              setState(() {
                _failure = null;
                _step = _MoveStep.auth;
              });
            },
            child: Text(t('syncSetup.change')),
          ),
        ],
      ),
      _MoveStep.address => FormPage(
        title: t('syncSetup.newAddressTitle'),
        step: ctx,
        onBack: _backToWhat,
        children: [
          TextField(
            controller: _newAddress,
            keyboardType: TextInputType.url,
            autocorrect: false,
            enableSuggestions: false,
            enableIMEPersonalizedLearning: false,
            decoration: InputDecoration(
              labelText: t('syncSetup.serverAddress'),
              hintText: 'https://',
              helperText: t('syncSetup.newAddressHint'),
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
          FilledButton(
            onPressed: () {
              final address = _newAddress.text.trim();
              if (address.isEmpty) return setState(() => _missingFirst = true);
              if (!isValidSyncAddress(address: address)) return setState(() => _wrong = 'address');
              setState(() {
                _failure = null;
                _step = _MoveStep.auth;
              });
            },
            child: Text(t('syncSetup.change')),
          ),
        ],
      ),
      _MoveStep.code => FormPage(
        title: t('syncSetup.typeCodeTitle'),
        step: ctx,
        onBack: isBusy ? null : (widget.startsWithCode ? leave : _backToWhat),
        children: [
          Text(t('syncSetup.codeAbout', {'vault': vaultName})),
          TextField(
            controller: _code,
            maxLines: 3,
            autocorrect: false,
            enableSuggestions: false,
            enableIMEPersonalizedLearning: false,
            decoration: InputDecoration(
              labelText: t('syncSetup.updateCode'),
              hintText: 'y3p-store:',
              errorText: _missingFirst ? t('syncSetup.pasteUpdate') : null,
            ),
            onChanged: (_) => setState(() => _missingFirst = false),
          ),
          NoCopy(
            child: TextField(
              controller: _codePassword,
              contextMenuBuilder: pasteMenu,
              autocorrect: false,
              enableSuggestions: false,
              enableIMEPersonalizedLearning: false,
              decoration: InputDecoration(
                labelText: t('syncSetup.codePassword'),
                helperText: t('syncSetup.codePasswordHint'),
                errorText: _missingSecond
                    ? t('syncSetup.typeCodePassword')
                    : _wrong == 'code'
                    ? t('syncSetup.wrongUpdate')
                    : null,
                errorMaxLines: 3,
              ),
              onChanged: (_) => setState(() {
                _missingSecond = false;
                _wrong = null;
              }),
              onSubmitted: (_) => _readCode(),
            ),
          ),
          if (_failure case (:final title, :final text)) ProblemText.text(text, title: title),
          BusyButton(text: t('common.continue'), isBusy: isBusy, onPressed: _readCode),
        ],
      ),
      _MoveStep.preview => FormPage(
        title: t('syncSetup.followTitle'),
        step: ctx,
        onBack: isBusy ? null : _backToWhat,
        children: [
          if (_preview case final preview?) ...[
            if (cloudOf(preview.kind) case final cloud?) ...[
              Warning(title: storageLabel(preview.kind), text: t('native.syncCloudUnsupported', {'cloud': cloud.name})),
              OutlinedButton(onPressed: _backToWhat, child: Text(t('common.back'))),
            ] else ...[
              Text(
                preview.isSame
                    ? t('syncSetup.foundSame', {'storage': storageKey(preview.kind), 'vault': vaultName})
                    : t('syncSetup.foundNew', {'storage': storageKey(preview.kind), 'vault': vaultName, 'owner': ''}),
              ),
              Text(preview.address, style: const TextStyle(fontWeight: FontWeight.w600)),
              Text(t('syncSetup.checkAddress')),
              if (_failure case (:final title, :final text)) ProblemText.text(text, title: title),
              BusyButton(text: t('common.goOn'), isBusy: isBusy, onPressed: _follow),
              OutlinedButton(onPressed: isBusy ? null : _backToWhat, child: Text(t('common.back'))),
            ],
          ],
        ],
      ),
      _MoveStep.auth => FormPage(
        title: _what == _MoveWhat.other
            ? t('syncSetup.moveNow')
            : _what == _MoveWhat.key
            ? t('syncSetup.newKeyTitle')
            : t('syncSetup.newAddressTitle'),
        step: ctx,
        onBack: isBusy
            ? null
            : () => setState(() {
                _step = switch (_what) {
                  _MoveWhat.other =>
                    _placeKind == SyncPlaceKind.sameServer ? _MoveStep.placeWhere : _MoveStep.placeDetails,
                  _MoveWhat.key => _MoveStep.key,
                  _MoveWhat.address => _MoveStep.address,
                  _ => _MoveStep.what,
                };
              }),
        children: [
          if (_failure case (:final title, :final text)) ProblemText.text(text, title: title),
          SyncAuthForm(
            vault: widget.vault,
            button: _what == _MoveWhat.other ? t('syncSetup.moveNow') : t('syncSetup.change'),
            isBusy: isBusy,
            problem: _failure != null ? null : problem,
            onSubmit: _submitAuth,
          ),
        ],
      ),
    };
  }
}

/// Generates update codes for other devices after moving storage or rotating access.
class UpdateCodesPage extends StatefulWidget {
  const UpdateCodesPage({super.key, required this.vault, required this.kind, this.isDone = false});

  final String vault;
  final SyncStorageKind kind;
  final bool isDone;

  @override
  State<UpdateCodesPage> createState() => _UpdateCodesPageState();
}

class _UpdateCodesPageState extends State<UpdateCodesPage> with Try {
  List<SyncDeviceView>? _others;
  String? _targetDevice;
  bool _askAuth = false;
  SyncCode? _code;
  bool _expired = false;
  ({String title, String text})? _failure;

  @override
  void initState() {
    super.initState();
    seconds.addListener(_checkExpiry);
    unawaited(_load());
  }

  void _checkExpiry() {
    final ends = _code?.endsMs;
    if (ends != null && !_expired && formatCountdown(ends, DateTime.now().millisecondsSinceEpoch) == '') {
      if (mounted) setState(() => _expired = true);
    }
  }

  Future<void> _load() => attempt(() async {
    setState(() => _failure = null);
    try {
      final result = await syncDevices(vault: widget.vault);
      if (!mounted) return;
      if (result.devices case final devices?) {
        setState(
          () => _others = [
            for (final d in devices)
              if (!d.isThis && !d.isRemoved) d,
          ],
        );
        return;
      }
      if (result.notDone case final notDone?) {
        setState(() => _failure = outcomeMessage(notDone, widget.kind));
      }
    } on Problem catch (error) {
      if (mounted) setState(() => _failure = failureText(error, widget.kind));
    }
  });

  Future<void> _make(SyncAuth auth) => attempt(() async {
    setState(() {
      _failure = null;
      _expired = false;
    });
    final result = await makeUpdateCode(vault: widget.vault, device: _targetDevice, auth: auth);
    if (!mounted) return;
    if (result.code case final code?) {
      setState(() {
        _askAuth = false;
        _code = code;
      });
      return;
    }
    if (result.notDone case final notDone?) {
      setState(() => _failure = outcomeMessage(notDone, widget.kind));
    }
  });

  @override
  void dispose() {
    seconds.removeListener(_checkExpiry);
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final vaultState = Shell.of(context).vault(widget.vault);
    if (vaultState == null) return const Scaffold();
    final vaultName = isolated(nameOf(vaultState));
    final others = _others;
    final targetName = _targetDevice != null && others != null ? deviceNameOf(others, _targetDevice!) : null;
    void leave() => Navigator.of(context).pop();
    return FormPage(
      title: targetName != null ? t('syncSetup.updateFor', {'name': targetName}) : t('syncSetup.bringOthers'),
      step: t('sync.context', {'vault': vaultName}),
      onBack: isBusy ? null : leave,
      children: [
        if (widget.isDone && _code == null) Text(t('syncSetup.moveDone', {'vault': vaultName})),
        if (_failure case (:final title, :final text)) ProblemText.text(text, title: title),
        if (_askAuth)
          SyncAuthForm(
            vault: widget.vault,
            button: t('syncSetup.makeCode'),
            isBusy: isBusy,
            problem: problem,
            problemTitle: t('syncSetup.noCodeTitle'),
            onSubmit: _make,
            onBack: () => setState(() => _askAuth = false),
          )
        else if (_code != null && _expired) ...[
          Text(targetName != null ? t('syncSetup.updateOverFor', {'name': targetName}) : t('syncSetup.updateOver')),
          FilledButton(
            onPressed: () => setState(() {
              _code = null;
              _expired = false;
              _askAuth = true;
            }),
            child: Text(t('syncSetup.newCode')),
          ),
          OutlinedButton(onPressed: leave, child: Text(t('common.done'))),
        ] else if (_code case final code?) ...[
          CodeDisplay(
            given: code,
            kind: 'update',
            vaultName: vaultName,
            storage: widget.kind,
            onExpired: () => setState(() => _expired = true),
          ),
          FilledButton(onPressed: leave, child: Text(t('common.done'))),
        ] else if (others == null) ...[
          if (_failure == null)
            const Center(child: CircularProgressIndicator())
          else
            FilledButton(onPressed: _load, child: Text(t('common.tryAgain'))),
        ] else if (others.isEmpty) ...[
          Text(t('syncSetup.noOthers')),
          FilledButton(onPressed: leave, child: Text(t('common.done'))),
        ] else ...[
          Text(widget.kind == SyncStorageKind.server ? t('syncSetup.eachCode') : t('syncSetup.oneCode')),
          for (final device in others)
            ListTile(
              contentPadding: EdgeInsets.zero,
              title: Text(deviceNameOf(others, device.id)),
              subtitle: !device.hasFile ? Text(t('syncSetup.notHere')) : null,
              trailing: widget.kind == SyncStorageKind.server
                  ? OutlinedButton(
                      onPressed: () => setState(() {
                        _targetDevice = device.id;
                        _askAuth = true;
                      }),
                      child: Text(t('syncSetup.makeCode')),
                    )
                  : null,
            ),
          if (widget.kind != SyncStorageKind.server)
            FilledButton(
              onPressed: () => setState(() {
                _targetDevice = null;
                _askAuth = true;
              }),
              child: Text(t('syncSetup.makeCode')),
            ),
          OutlinedButton(onPressed: leave, child: Text(t('common.done'))),
        ],
      ],
    );
  }
}
