import 'dart:async';
import 'dart:convert';
import 'dart:typed_data';

import 'package:material_ui/material_ui.dart';

import '../../platform/clipboard.dart';
import '../../platform/files.dart';
import '../../rust/dart/keys.dart';
import '../../rust/dart/sync.dart';
import '../../rust/problem.dart';
import '../../ui/parts.dart';
import '../../ui/seconds.dart';
import '../../ui/texts.dart';
import '../vault/unlock.dart';
import 'sync_texts.dart';

S3Config emptyS3() =>
    const S3Config(address: '', region: '', bucket: '', folder: '', keyId: '', secret: '', pathStyle: true);

String? s3FieldError(String? field) => switch (field) {
  'address' => t('syncSetup.wrongAddress'),
  'region' => t('syncSetup.typeRegion'),
  'bucket' => t('syncSetup.typeBucket'),
  'folder' => t('syncSetup.wrongFolder'),
  'keyId' => t('syncSetup.typeKeyId'),
  'secret' => t('syncSetup.typeSecretKey'),
  'pathStyle' => t('syncSetup.needsPathStyle'),
  _ => null,
};

({String title, String text})? outcomeMessage(SyncOutcomeView outcome, SyncStorageKind kind) {
  switch (outcome.kind) {
    case SyncOutcomeKind.off:
    case SyncOutcomeKind.synced:
      return null;
    case SyncOutcomeKind.ask:
      return (title: t('sync.askTitle'), text: t('sync.ask'));
    case SyncOutcomeKind.stopped:
      return switch (outcome.stopped) {
        SyncStopped.removed => (title: t('sync.removedTitle'), text: t('sync.removed')),
        SyncStopped.tooLarge => (title: t('sync.vaultTooLargeTitle'), text: t('sync.vaultTooLarge')),
        SyncStopped.tooLargeTogether => (title: t('sync.togetherTooLargeTitle'), text: t('sync.togetherTooLarge')),
        SyncStopped.newerVersion => (title: t('sync.update'), text: t('sync.newerVersion')),
        SyncStopped.moved => (title: t('sync.elsewhereTitle'), text: t('sync.elsewhere')),
        SyncStopped.freshKeys => (title: t('sync.freshKeysTitle'), text: t('sync.freshKeys')),
        null => (title: t('sync.paused'), text: t('errors.other')),
      };
  }
}

/// Editable fields for S3-compatible storage settings, with optional live test button.
class S3Fields extends StatefulWidget {
  const S3Fields({super.key, required this.value, required this.onChanged, this.wrong, this.testVault});

  final S3Config value;
  final ValueChanged<S3Config> onChanged;
  final String? wrong;

  /// When set, shows a button to run `testS3` against this open vault.
  final String? testVault;

  @override
  State<S3Fields> createState() => _S3FieldsState();
}

class _S3FieldsState extends State<S3Fields> with Try {
  late final _address = TextEditingController(text: widget.value.address);
  late final _bucket = TextEditingController(text: widget.value.bucket);
  late final _region = TextEditingController(text: widget.value.region);
  late final _folder = TextEditingController(text: widget.value.folder);
  late final _keyId = TextEditingController(text: widget.value.keyId);
  late final _secret = TextEditingController(text: widget.value.secret);
  bool _testOk = false;

  S3Config _build(bool pathStyle) => S3Config(
    address: _address.text.trim(),
    region: _region.text.trim(),
    bucket: _bucket.text.trim(),
    folder: _folder.text.trim(),
    keyId: _keyId.text.trim(),
    secret: _secret.text,
    pathStyle: pathStyle,
  );

  void _emit([bool? pathStyle]) {
    if (_testOk || problem != null) {
      setState(() {
        _testOk = false;
        problem = null;
      });
    }
    widget.onChanged(_build(pathStyle ?? widget.value.pathStyle));
  }

  Future<void> _test() => attempt(() async {
    final vault = widget.testVault!;
    final config = _build(widget.value.pathStyle);
    final bad = s3SettingProblem(settings: config);
    if (bad != null) {
      widget.onChanged(config);
      throw Problem.invalidValue;
    }
    await testS3(vault: vault, settings: config);
    if (mounted) setState(() => _testOk = true);
  });

  @override
  void dispose() {
    _address.dispose();
    _bucket.dispose();
    _region.dispose();
    _folder.dispose();
    _keyId.dispose();
    _secret.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final wrong = widget.wrong;
    final failure = problem is Problem && problem != Problem.invalidValue
        ? failureText(problem! as Problem, SyncStorageKind.s3)
        : null;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: 12,
      children: [
        TextField(
          controller: _address,
          keyboardType: TextInputType.url,
          autocorrect: false,
          enableSuggestions: false,
          enableIMEPersonalizedLearning: false,
          decoration: InputDecoration(
            labelText: t('syncSetup.address'),
            hintText: 'https://',
            helperText: t('syncSetup.addressHint'),
            errorText: wrong == 'address' ? s3FieldError(wrong) : null,
            errorMaxLines: 3,
          ),
          onChanged: (_) => _emit(),
        ),
        TextField(
          controller: _bucket,
          autocorrect: false,
          enableSuggestions: false,
          enableIMEPersonalizedLearning: false,
          decoration: InputDecoration(
            labelText: t('syncSetup.bucket'),
            errorText: wrong == 'bucket' ? s3FieldError(wrong) : null,
            errorMaxLines: 3,
          ),
          onChanged: (_) => _emit(),
        ),
        TextField(
          controller: _region,
          autocorrect: false,
          enableSuggestions: false,
          enableIMEPersonalizedLearning: false,
          decoration: InputDecoration(
            labelText: t('syncSetup.region'),
            errorText: wrong == 'region' ? s3FieldError(wrong) : null,
            errorMaxLines: 3,
          ),
          onChanged: (_) => _emit(),
        ),
        TextField(
          controller: _folder,
          autocorrect: false,
          enableSuggestions: false,
          enableIMEPersonalizedLearning: false,
          decoration: InputDecoration(
            labelText: t('syncSetup.folder'),
            errorText: wrong == 'folder' ? s3FieldError(wrong) : null,
            errorMaxLines: 3,
          ),
          onChanged: (_) => _emit(),
        ),
        TextField(
          controller: _keyId,
          autocorrect: false,
          enableSuggestions: false,
          enableIMEPersonalizedLearning: false,
          decoration: InputDecoration(
            labelText: t('syncSetup.keyId'),
            errorText: wrong == 'keyId' ? s3FieldError(wrong) : null,
            errorMaxLines: 3,
          ),
          onChanged: (_) => _emit(),
        ),
        PasswordField(
          controller: _secret,
          label: t('syncSetup.secretKey'),
          error: wrong == 'secret' ? s3FieldError(wrong) : null,
          onChanged: _emit,
        ),
        CheckboxListTile(
          contentPadding: EdgeInsets.zero,
          value: widget.value.pathStyle,
          onChanged: (checked) => _emit(checked ?? false),
          title: Text(t('syncSetup.pathStyle')),
          subtitle: Text(t('syncSetup.pathStyleHint')),
        ),
        if (wrong == 'pathStyle') ProblemText.text(s3FieldError(wrong)!),
        if (widget.testVault != null) ...[
          if (failure case (:final title, :final text)) ProblemText.text(text, title: title),
          if (_testOk) Hint(t('native.syncTestS3Ok')),
          BusyButton(text: t('native.syncTestS3'), isBusy: isBusy, isMain: false, onPressed: _test),
        ],
      ],
    );
  }
}

/// Asks for the vault's master password or recovery kit before sensitive sync actions.
class SyncAuthForm extends StatefulWidget {
  const SyncAuthForm({
    super.key,
    required this.vault,
    required this.button,
    required this.isBusy,
    required this.onSubmit,
    this.problem,
    this.problemTitle,
    this.onBack,
  });

  final String vault;
  final String button;
  final bool isBusy;
  final Future<void> Function(SyncAuth auth) onSubmit;
  final Object? problem;
  final String? problemTitle;
  final VoidCallback? onBack;

  @override
  State<SyncAuthForm> createState() => _SyncAuthFormState();
}

class _SyncAuthFormState extends State<SyncAuthForm> with Wait {
  final _password = TextEditingController();
  final _kit = TextEditingController();
  bool _usesKit = false;
  bool _isStrict = false;
  String? _localError;

  @override
  void initState() {
    super.initState();
    unawaited(lookAtWait(widget.vault));
  }

  Future<void> _submit() async {
    if (widget.isBusy || wait > 0) return;
    setState(() => _localError = null);
    if (_usesKit) {
      final typed = symbolsOf(_kit.text);
      if (typed.length != 30) {
        setState(() => _localError = t('syncSetup.wrongKit'));
        return;
      }
      final bool strict;
      try {
        strict = await isStrictKit(kit: _kit.text);
      } on Problem catch (error) {
        if (mounted) setState(() => _localError = problemText(error));
        return;
      }
      if (!mounted) return;
      if (strict && !_isStrict) {
        setState(() => _isStrict = true);
        return;
      }
      if (strict && _password.text.isEmpty) {
        setState(() => _localError = t('common.typePassword'));
        return;
      }
      await widget.onSubmit(SyncAuth(password: strict ? _password.text : '', kit: _kit.text));
    } else {
      if (_password.text.isEmpty) {
        setState(() => _localError = t('common.typePassword'));
        return;
      }
      await widget.onSubmit(SyncAuth(password: _password.text));
    }
    if (mounted) await lookAtWait(widget.vault);
  }

  @override
  void dispose() {
    _password.dispose();
    _kit.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final wrong = widget.problem == Problem.wrongCredential;
    final wrongText = _usesKit ? (_isStrict ? t('errors.wrongKitAndPassword') : t('errors.wrongKit')) : t('lock.wrong');
    final otherProblem = widget.problem != null && !wrong && widget.problem != Problem.tooSoon ? widget.problem : null;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: 12,
      children: [
        Text(t('keys.askAbout')),
        if (_usesKit) ...[
          KitField(
            controller: _kit,
            error: _localError != null && !_isStrict ? _localError : (wrong && !_isStrict ? wrongText : null),
            onChanged: () => setState(() {
              _isStrict = false;
              _localError = null;
            }),
            onSubmitted: _submit,
          ),
          if (_isStrict) ...[
            Text(t('lock.strict')),
            PasswordField(
              controller: _password,
              autofocus: true,
              error: _localError ?? (wrong ? wrongText : null),
              onChanged: () => setState(() => _localError = null),
              onSubmitted: _submit,
            ),
          ],
        ] else
          PasswordField(
            controller: _password,
            autofocus: true,
            error: _localError ?? (wrong ? wrongText : null),
            onChanged: () => setState(() => _localError = null),
            onSubmitted: _submit,
          ),
        Align(
          alignment: Alignment.centerLeft,
          child: TextButton(
            onPressed: widget.isBusy
                ? null
                : () => setState(() {
                    _usesKit = !_usesKit;
                    _isStrict = false;
                    _localError = null;
                  }),
            child: Text(_usesKit ? t('common.usePassword') : t('common.useKit')),
          ),
        ),
        if (otherProblem != null) ProblemText(otherProblem, title: widget.problemTitle),
        BusyButton(
          text: wait > 0 ? t('lock.wait', {'number': wait}) : widget.button,
          isBusy: widget.isBusy,
          onPressed: wait > 0 ? null : _submit,
        ),
        if (widget.onBack case final onBack?)
          TextButton(onPressed: widget.isBusy ? null : onBack, child: Text(t('common.back'))),
      ],
    );
  }
}

/// Displays a pairing or update code with its separate one-time password and live countdown.
class CodeDisplay extends StatefulWidget {
  const CodeDisplay({
    super.key,
    required this.given,
    required this.kind,
    required this.vaultName,
    required this.storage,
    this.extra,
    this.onExpired,
  });

  final SyncCode given;

  /// `'pairing'` or `'update'`
  final String kind;
  final String vaultName;
  final SyncStorageKind storage;
  final Widget? extra;
  final VoidCallback? onExpired;

  @override
  State<CodeDisplay> createState() => _CodeDisplayState();
}

class _CodeDisplayState extends State<CodeDisplay> {
  late final _codeController = TextEditingController(text: widget.given.code);
  bool _copied = false;
  bool _savedFile = false;
  Object? _actionProblem;
  bool _reportedExpired = false;

  @override
  void initState() {
    super.initState();
    seconds.addListener(_tick);
  }

  void _tick() {
    if (!mounted) return;
    final left = formatCountdown(widget.given.endsMs, DateTime.now().millisecondsSinceEpoch);
    setState(() {});
    if (left == '' && !_reportedExpired) {
      _reportedExpired = true;
      widget.onExpired?.call();
    }
  }

  @override
  void didUpdateWidget(CodeDisplay oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (oldWidget.given.code != widget.given.code) {
      _codeController.text = widget.given.code;
      _copied = false;
      _savedFile = false;
      _reportedExpired = false;
    }
  }

  Future<void> _copy() async {
    setState(() => _actionProblem = null);
    try {
      await copySensitiveText(widget.given.code);
      if (mounted) setState(() => _copied = true);
    } catch (error) {
      if (mounted) setState(() => _actionProblem = error);
    }
  }

  Future<void> _saveFile() async {
    setState(() => _actionProblem = null);
    try {
      final place = await createFile('${t('syncSetup.codeFile')}.txt');
      if (place == null) return;
      final bytes = Uint8List.fromList(utf8.encode(widget.given.code));
      await writeFile(place, bytes);
      if (mounted) setState(() => _savedFile = true);
    } catch (error) {
      if (mounted) setState(() => _actionProblem = error);
    }
  }

  @override
  void dispose() {
    seconds.removeListener(_tick);
    _codeController.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final cloud = cloudOf(widget.storage);
    final isPairing = widget.kind == 'pairing';
    final left = formatCountdown(widget.given.endsMs, DateTime.now().millisecondsSinceEpoch);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: 16,
      children: [
        Text(t('syncSetup.step1', {'kind': widget.kind}), style: Theme.of(context).textTheme.titleMedium),
        Hint(isPairing ? t('syncSetup.sendPairing') : t('syncSetup.sendUpdate', {'vault': widget.vaultName})),
        TextField(
          controller: _codeController,
          readOnly: true,
          maxLines: 4,
          enableIMEPersonalizedLearning: false,
          decoration: InputDecoration(labelText: isPairing ? t('syncSetup.pairingCode') : t('syncSetup.updateCode')),
        ),
        Wrap(
          spacing: 8,
          runSpacing: 8,
          children: [
            OutlinedButton.icon(
              onPressed: _copy,
              icon: const Icon(Icons.copy_outlined),
              label: Text(t('syncSetup.copyCode')),
            ),
            if (isPairing)
              OutlinedButton.icon(
                onPressed: _saveFile,
                icon: const Icon(Icons.save_outlined),
                label: Text(t('syncSetup.saveFile')),
              ),
          ],
        ),
        if (_copied) Hint(t('syncSetup.copied')),
        if (_savedFile) Hint(t('page.saved')),
        if (_actionProblem case final problem?) ProblemText(problem),
        Text(t('syncSetup.step2', {'kind': widget.kind}), style: Theme.of(context).textTheme.titleMedium),
        Text(
          widget.given.password,
          style: const TextStyle(
            fontSize: 24,
            fontWeight: FontWeight.w600,
            letterSpacing: 2,
            fontFeatures: [FontFeature.tabularFigures()],
          ),
        ),
        Hint(cloud != null ? t('syncSetup.neverSend') : t('syncSetup.neverSendBoth')),
        ?widget.extra,
        if (left != null && left.isNotEmpty)
          Rich(
            'syncSetup.worksFor',
            {'left': left},
            tags: {
              'time': (text) => TextSpan(
                text: text,
                style: const TextStyle(fontFeatures: [FontFeature.tabularFigures()], fontWeight: FontWeight.w600),
              ),
            },
          )
        else if (widget.storage == SyncStorageKind.s3)
          Warning(title: t('syncSetup.noEndTitle'), text: t('syncSetup.noEnd'))
        else if (cloud != null)
          Text(t('syncSetup.thenSignsIn', {'owner': cloud.owner})),
      ],
    );
  }
}
