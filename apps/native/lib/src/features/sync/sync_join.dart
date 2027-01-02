import 'dart:async';
import 'dart:convert';

import 'package:material_ui/material_ui.dart';

import '../../platform/files.dart';
import '../../rust/dart/keys.dart';
import '../../rust/dart/sync.dart';
import '../../rust/problem.dart';
import '../../ui/parts.dart';
import '../../ui/texts.dart';
import '../vault/unlock.dart';
import 'sync_parts.dart';
import 'sync_texts.dart';

enum _JoinStep { way, place, join }

/// Joins an existing synced vault using a pairing code, a server device code, or S3 settings.
class JoinVaultPage extends StatefulWidget {
  const JoinVaultPage({super.key, required this.deviceName, required this.onJoined, required this.onBack});

  final String deviceName;
  final ValueChanged<String> onJoined;
  final VoidCallback onBack;

  @override
  State<JoinVaultPage> createState() => _JoinVaultPageState();
}

class _JoinVaultPageState extends State<JoinVaultPage> with Try {
  _JoinStep _step = _JoinStep.way;
  bool _byKit = false;
  SyncStorageKind _place = SyncStorageKind.server;
  final _code = TextEditingController();
  final _pairingPassword = TextEditingController();
  final _address = TextEditingController();
  final _deviceCode = TextEditingController();
  S3Config _s3 = emptyS3();
  final _password = TextEditingController();
  final _kit = TextEditingController();
  late final _device = TextEditingController(text: widget.deviceName);
  bool _usesKit = false;
  bool _isStrict = false;
  String? _wrong;
  bool _missingFirst = false;
  bool _missingSecond = false;
  bool _missingDevice = false;
  ({String title, String text})? _failure;
  SyncJoinPreview? _preview;
  int? _token;

  void _cancelToken() {
    final token = _token;
    _token = null;
    _preview = null;
    if (token != null) unawaited(cancelJoin(token: token));
  }

  Future<void> _pickFile() async {
    try {
      final bytes = await openFile();
      if (bytes == null || !mounted) return;
      final text = utf8.decode(bytes);
      setState(() {
        _code.text = text.trim();
        _missingFirst = false;
        _failure = null;
      });
    } on FormatException {
      if (mounted) setState(() => _failure = (title: t('syncSetup.noPairingTitle'), text: t('syncSetup.noPairing')));
    }
  }

  Future<void> _start() => attempt(() async {
    setState(() {
      _failure = null;
      _wrong = null;
      _missingFirst = false;
      _missingSecond = false;
    });
    final JoinInput input;
    if (!_byKit) {
      final code = _code.text.trim();
      final password = _pairingPassword.text.trim();
      if (code.isEmpty || password.isEmpty) {
        setState(() {
          _missingFirst = code.isEmpty;
          _missingSecond = password.isEmpty;
        });
        return;
      }
      input = JoinInput(kind: JoinKind.pairing, code: code, password: password);
    } else if (_place == SyncStorageKind.s3) {
      final bad = s3SettingProblem(settings: _s3);
      if (bad != null) {
        setState(() => _wrong = bad);
        return;
      }
      input = JoinInput(kind: JoinKind.s3, s3: _s3);
    } else {
      final address = _address.text.trim();
      final code = _deviceCode.text.trim();
      if (address.isEmpty || code.isEmpty) {
        setState(() {
          _missingFirst = address.isEmpty;
          _missingSecond = code.isEmpty;
        });
        return;
      }
      if (!isValidSyncAddress(address: address)) {
        setState(() => _wrong = 'address');
        return;
      }
      input = JoinInput(kind: JoinKind.serverCode, address: address, code: code);
    }
    _cancelToken();
    final kind = _byKit && _place == SyncStorageKind.s3 ? SyncStorageKind.s3 : SyncStorageKind.server;
    try {
      final preview = await startJoin(from: input);
      if (!mounted) {
        unawaited(cancelJoin(token: preview.token));
        return;
      }
      setState(() {
        _preview = preview;
        _token = preview.token;
        _usesKit = _byKit;
        _isStrict = false;
        _step = _JoinStep.join;
      });
    } on Problem catch (error) {
      if (!mounted) return;
      setState(() {
        if (!_byKit && (error == Problem.wrongCredential || error == Problem.code || error == Problem.typingMistake)) {
          _wrong = 'pairing';
        } else if (!_byKit &&
            (error == Problem.damaged ||
                error == Problem.unknownFormat ||
                error == Problem.invalidContents ||
                error == Problem.wrongCodeKind)) {
          _failure = (title: t('syncSetup.notWholePairingTitle'), text: t('syncSetup.notWholePairing'));
        } else if (error == Problem.hasVault) {
          _failure = (title: t('syncSetup.isHere'), text: t('native.hasVault'));
        } else if (error == Problem.removed) {
          _failure = (title: t('syncSetup.isHere'), text: t('native.isRemoved'));
        } else {
          _failure = failureText(error, kind);
        }
      });
    }
  });

  Future<void> _join() => attempt(() async {
    final token = _token;
    final preview = _preview;
    if (token == null || preview == null) return;
    setState(() {
      _failure = null;
      _missingDevice = _device.text.trim().isEmpty;
      _missingFirst = false;
      _missingSecond = false;
    });
    if (_missingDevice) return;

    try {
      SyncAuth auth;
      if (_usesKit) {
        if (symbolsOf(_kit.text).length != 30) {
          setState(() => _missingFirst = true);
          return;
        }
        final strict = await isStrictKit(kit: _kit.text);
        if (!mounted) return;
        if (strict && !_isStrict) {
          setState(() => _isStrict = true);
          return;
        }
        if (strict && _password.text.isEmpty) {
          setState(() => _missingSecond = true);
          return;
        }
        auth = SyncAuth(password: strict ? _password.text : '', kit: _kit.text);
      } else {
        if (_password.text.isEmpty) {
          setState(() => _missingSecond = true);
          return;
        }
        auth = SyncAuth(password: _password.text);
      }

      final id = await finishJoin(token: token, auth: auth, deviceName: _device.text.trim());
      _token = null;
      _preview = null;
      if (mounted) widget.onJoined(id);
    } on Problem catch (error) {
      if (!mounted) return;
      setState(() {
        if (error == Problem.typingMistake || error == Problem.wrongCodeKind) {
          _failure = (title: t('syncSetup.notSavedTitle'), text: t('errors.typingMistake'));
        } else if (error == Problem.wrongCredential) {
          _failure = (
            title: t('syncSetup.notSavedTitle'),
            text: _usesKit ? t('syncSetup.wrongKit') : t('syncSetup.wrongPassword'),
          );
        } else if (error == Problem.needsNewerVersion) {
          _failure = (
            title: t('sync.update'),
            text: _isStrict
                ? t('syncSetup.joinNewerStrict')
                : _usesKit
                ? t('syncSetup.joinNewer')
                : t('syncSetup.joinNewerPassword'),
          );
        } else if (error == Problem.notFound) {
          _token = null;
          _failure = (title: t('syncSetup.tookLongTitle'), text: t('syncSetup.tookLong'));
        } else if (error == Problem.hasVault) {
          _failure = (title: t('syncSetup.isHere'), text: t('native.hasVault'));
        } else if (error == Problem.removed) {
          _failure = (title: t('syncSetup.isHere'), text: t('native.isRemoved'));
        } else if (error == Problem.wrongPlace) {
          _failure = (title: t('syncSetup.notSavedTitle'), text: t('syncSetup.otherVault'));
        } else if (error == Problem.changed) {
          _failure = (title: t('syncSetup.notSavedTitle'), text: t('syncSetup.keysChanged'));
        } else if (error == Problem.gone) {
          _failure = (title: t('syncSetup.behindTitle'), text: t('syncSetup.behind'));
        } else {
          _failure = failureText(error, preview.kind);
        }
      });
    }
  });

  @override
  void dispose() {
    _cancelToken();
    _code.dispose();
    _pairingPassword.dispose();
    _address.dispose();
    _deviceCode.dispose();
    _password.dispose();
    _kit.dispose();
    _device.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return switch (_step) {
      _JoinStep.way => FormPage(
        title: t('start.join'),
        step: t('syncSetup.onThisDevice'),
        onBack: isBusy
            ? null
            : () {
                _cancelToken();
                widget.onBack();
              },
        children: [
          RadioGroup<bool>(
            groupValue: _byKit,
            onChanged: (value) {
              if (value != null) {
                setState(() {
                  _byKit = value;
                  _failure = null;
                  _wrong = null;
                });
              }
            },
            child: Column(
              children: [
                RadioListTile(
                  contentPadding: EdgeInsets.zero,
                  value: false,
                  title: Text(t('syncSetup.withDevice')),
                  subtitle: Text(t('syncSetup.withDeviceHint')),
                ),
                RadioListTile(
                  contentPadding: EdgeInsets.zero,
                  value: true,
                  title: Text(t('syncSetup.withKit')),
                  subtitle: Text(t('syncSetup.withKitHint', {'clouds': 'none', 'owner': ''})),
                ),
              ],
            ),
          ),
          if (!_byKit) ...[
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
            Align(
              alignment: Alignment.centerLeft,
              child: TextButton(onPressed: isBusy ? null : _pickFile, child: Text(t('syncSetup.chooseFile'))),
            ),
            NoCopy(
              child: TextField(
                controller: _pairingPassword,
                contextMenuBuilder: pasteMenu,
                autocorrect: false,
                enableSuggestions: false,
                enableIMEPersonalizedLearning: false,
                decoration: InputDecoration(
                  labelText: t('syncSetup.pairingPassword'),
                  helperText: t('syncSetup.pairingPasswordHint'),
                  errorText: _missingSecond
                      ? t('syncSetup.typePairingPassword')
                      : _wrong == 'pairing'
                      ? t('syncSetup.wrongPairing')
                      : null,
                  errorMaxLines: 3,
                ),
                onChanged: (_) => setState(() {
                  _missingSecond = false;
                  _wrong = null;
                }),
                onSubmitted: (_) => _start(),
              ),
            ),
          ],
          if (_failure case (:final title, :final text)) ProblemText.text(text, title: title),
          BusyButton(
            text: t('common.continue'),
            isBusy: isBusy,
            onPressed: _byKit ? () => setState(() => _step = _JoinStep.place) : _start,
          ),
          OutlinedButton(onPressed: isBusy ? null : widget.onBack, child: Text(t('common.cancel'))),
        ],
      ),
      _JoinStep.place => FormPage(
        title: t('syncSetup.whereIsVault'),
        step: t('start.join'),
        onBack: isBusy ? null : () => setState(() => _step = _JoinStep.way),
        children: [
          RadioGroup<SyncStorageKind>(
            groupValue: _place,
            onChanged: (value) {
              if (value != null) {
                setState(() {
                  _place = value;
                  _failure = null;
                  _wrong = null;
                });
              }
            },
            child: Column(
              children: [
                RadioListTile(
                  contentPadding: EdgeInsets.zero,
                  value: SyncStorageKind.server,
                  title: Text(t('syncSetup.onServer')),
                  subtitle: Text(t('syncSetup.onServerHint')),
                ),
                RadioListTile(
                  contentPadding: EdgeInsets.zero,
                  value: SyncStorageKind.s3,
                  title: Text(t('syncSetup.inS3')),
                  subtitle: Text(t('syncSetup.inS3Hint')),
                ),
              ],
            ),
          ),
          if (_place == SyncStorageKind.server) ...[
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
              controller: _deviceCode,
              label: t('syncSetup.deviceCode'),
              hint: t('syncSetup.deviceCodeHint'),
              error: _missingSecond ? t('syncSetup.typeDeviceCode') : null,
              onChanged: () => setState(() => _missingSecond = false),
              onSubmitted: _start,
            ),
          ] else
            S3Fields(
              value: _s3,
              wrong: _wrong,
              onChanged: (value) => setState(() {
                _s3 = value;
                _wrong = null;
              }),
            ),
          if (_failure case (:final title, :final text)) ProblemText.text(text, title: title),
          BusyButton(text: t('common.continue'), isBusy: isBusy, onPressed: _start),
          OutlinedButton(
            onPressed: isBusy ? null : () => setState(() => _step = _JoinStep.way),
            child: Text(t('common.back')),
          ),
        ],
      ),
      _JoinStep.join => FormPage(
        title: t('syncSetup.joining'),
        step: t('start.join'),
        onBack: isBusy
            ? null
            : () {
                _cancelToken();
                setState(() => _step = _byKit ? _JoinStep.place : _JoinStep.way);
              },
        children: [
          if (_preview case final preview?)
            if (preview.needsCloudSignIn || cloudOf(preview.kind) != null) ...[
              Warning(
                title: storageLabel(preview.kind),
                text: t('native.syncCloudUnsupported', {'cloud': storageLabel(preview.kind)}),
              ),
              OutlinedButton(
                onPressed: () {
                  _cancelToken();
                  setState(() => _step = _byKit ? _JoinStep.place : _JoinStep.way);
                },
                child: Text(t('common.back')),
              ),
            ] else ...[
              Warning(
                isQuiet: true,
                title: t('syncSetup.foundAt', {'storage': storageKey(preview.kind), 'cloud': ''}),
                text: preview.address,
              ),
              if (!_byKit) Text(t('syncSetup.checkAddress')),
              if (_usesKit) ...[
                KitField(
                  controller: _kit,
                  error: _missingFirst ? t('syncSetup.wrongKit') : null,
                  onChanged: () => setState(() {
                    _isStrict = false;
                    _missingFirst = false;
                    _failure = null;
                  }),
                  onSubmitted: _join,
                ),
                if (_isStrict) Text(t('lock.strict')),
              ],
              if (!_usesKit || _isStrict)
                PasswordField(
                  controller: _password,
                  hint: _usesKit ? null : t('syncSetup.passwordHint'),
                  error: _missingSecond ? t('common.typePassword') : null,
                  onChanged: () => setState(() {
                    _missingSecond = false;
                    _failure = null;
                  }),
                  onSubmitted: _join,
                ),
              if (!_byKit)
                Align(
                  alignment: Alignment.centerLeft,
                  child: TextButton(
                    onPressed: isBusy
                        ? null
                        : () => setState(() {
                            _usesKit = !_usesKit;
                            _isStrict = false;
                            _failure = null;
                          }),
                    child: Text(_usesKit ? t('common.usePassword') : t('common.useKit')),
                  ),
                ),
              TextField(
                controller: _device,
                maxLength: 100,
                enableIMEPersonalizedLearning: false,
                decoration: InputDecoration(
                  labelText: t('syncSetup.nameOfDevice'),
                  helperText: t('syncSetup.nameOfDeviceHint'),
                  counterText: '',
                  errorText: _missingDevice ? t('common.giveDeviceName') : null,
                ),
                onChanged: (_) => setState(() => _missingDevice = false),
              ),
              if (_failure case (:final title, :final text)) ProblemText.text(text, title: title),
              BusyButton(text: t('syncSetup.joinNow'), isBusy: isBusy, onPressed: _join),
              OutlinedButton(
                onPressed: isBusy
                    ? null
                    : () {
                        _cancelToken();
                        setState(() => _step = _byKit ? _JoinStep.place : _JoinStep.way);
                      },
                child: Text(t('common.back')),
              ),
            ],
        ],
      ),
    };
  }
}
