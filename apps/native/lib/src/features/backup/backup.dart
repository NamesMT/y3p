import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../app/follow.dart';
import '../../platform/files.dart';
import '../../rust/dart.dart';
import '../../rust/dart/safety.dart';
import '../../rust/problem.dart';
import '../../ui/parts.dart';
import '../../ui/texts.dart';
import '../vault/unlock.dart';
import 'compare.dart';
import 'kit.dart';
import 'recovery.dart';

/// What is missing before the vault could come back, or nothing.
String? dangerOf(Safety safety) => switch (safety) {
  Safety(waitsFor: Access.password) => t('sync.confirmPassword'),
  Safety(waitsFor: Access.kit) => t('sync.confirmKit'),
  _ => _backupWarning(safety),
};

String? _backupWarning(Safety safety) => switch (safety) {
  Safety(hasKit: false) => t('common.saveKit'),
  Safety(backupMs: null) => t('backup.none'),
  Safety(lacks: null) => t('common.exportNew'),
  Safety(lacks: Lacks(:final entries, :final others)) when entries + others > 0 => t('backup.changesBehind', {
    'number': entries + others,
  }),
  _ => null,
};

/// The recovery kit, and the file that it opens.
class BackupPage extends StatefulWidget {
  const BackupPage({super.key, required this.vault});

  final String vault;

  @override
  State<BackupPage> createState() => _BackupPageState();
}

class _BackupPageState extends State<BackupPage> with Follow, Try {
  Safety? _safety;

  /// The name of the file that was just saved
  (String, String)? _saved;

  @override
  Future<void> read() async {
    try {
      final now = await safety(vault: widget.vault);
      if (!mounted) return;
      setState(() {
        if (_safety?.kit != now.kit) _saved = null;
        _safety = now;
      });
    } catch (_) {
      // It was locked meanwhile.
    }
  }

  Future<void> _export(String kit) => attempt(() async {
    setState(() => _saved = null);
    final now = DateTime.now();
    String two(int number) => number.toString().padLeft(2, '0');
    final day = '${now.year}-${two(now.month)}-${two(now.day)}';
    final name = 'y3p-$day-${two(now.hour)}${two(now.minute)}-$kit.y3p';
    final place = await createFile(name);
    if (place == null) return;
    final written = await writeFile(place, await startBackup(vault: widget.vault));
    await finishBackup(vault: widget.vault, read: written);
    if (mounted) setState(() => _saved = (name, kit));
  });

  void _makeKit() {
    final navigator = Navigator.of(context);
    unawaited(
      navigator.push(
        MaterialPageRoute<void>(
          builder: (_) => KitSteps(vault: widget.vault, old: _safety, onDone: navigator.pop),
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final now = _safety;
    if (now == null) return const Scaffold();
    final Safety(:kit, :hasKit, :backupMs, :lacks, :isStrict) = now;
    final day = backupMs == null ? '' : dateText(backupMs);
    return FormPage(
      title: t('backup.title'),
      step: isolated(now.vaultName),
      onBack: isBusy ? null : () => Navigator.of(context).pop(),
      children: [
        if (now.oldKit case final old?)
          Text(
            old.isStrict
                ? t('keys.unsavedStrict', {'id': old.id, 'vault': isolated(now.vaultName)})
                : t('keys.unsavedNormal', {'id': old.id, 'vault': isolated(now.vaultName)}),
          ),
        if (now.waitsFor case final access?) _Confirm(key: ValueKey((access, kit)), vault: widget.vault, safety: now),
        if (!hasKit && now.waitsFor != Access.kit)
          Warning(
            title: t('backup.noKitTitle'),
            text: kit == null ? t('backup.noKitAbout') : t('backup.kitNotSaved', {'kit': kit}),
          )
        else if (hasKit) ...[
          if (_backupWarning(now) case final danger?)
            Warning(
              title: danger,
              text: backupMs == null
                  ? t('backup.onlyKit', {'kit': kit!})
                  : lacks == null
                  ? t('backup.unknownAbout', {'date': day})
                  : t('backup.behindAbout', {'date': day}),
            )
          else
            Text(
              sentences([
                t('native.allInBackup', {'date': day}),
                t('backup.kitOpens', {'kit': kit!}),
              ]),
            ),
        ],
        if (lacks != null && lacks.entries > 0) ...[
          Section(t('backup.entriesBehind', {'number': lacks.entries})),
          for (final name in lacks.names) Text(isolated(name)),
        ],
        if (_saved case (final file, final savedKit) when savedKit == kit && hasKit)
          Warning(
            isQuiet: true,
            title: t('backup.saved'),
            text: sentences([
              t('backup.savedAbout', {'file': file}),
              t('backup.putAway', {'kind': isStrict ? 'strict' : 'normal', 'kit': kit!}),
            ]),
          ),
        if (problem case final problem?) ProblemText(problem, title: t('backup.notSaved')),
        if (hasKit) ...[
          Text(t('backup.keepAway')),
          BusyButton(text: t('common.exportNow'), isBusy: isBusy, onPressed: () => _export(kit!)),
          OutlinedButton(onPressed: isBusy ? null : _makeKit, child: Text(t('common.newKit'))),
        ] else
          FilledButton(onPressed: _makeKit, child: Text(kit == null ? t('kit.choose') : t('common.newKit'))),
        Hint(t('backup.whatOpens')),
        OutlinedButton(
          onPressed: isBusy
              ? null
              : () => Navigator.push(context, MaterialPageRoute<void>(builder: (_) => Copies(vault: widget.vault))),
          child: Text(t('backup.copies')),
        ),
        OutlinedButton(
          onPressed: isBusy
              ? null
              : () => Navigator.push(context, MaterialPageRoute<void>(builder: (_) => const DamagedFiles())),
          child: Text(t('native.damagedFiles')),
        ),
      ],
    );
  }
}

class _Confirm extends StatefulWidget {
  const _Confirm({super.key, required this.vault, required this.safety});
  final String vault;
  final Safety safety;

  @override
  State<_Confirm> createState() => _ConfirmState();
}

class _ConfirmState extends State<_Confirm> with Try, Wait {
  final _code = TextEditingController();
  final _password = TextEditingController();

  bool get _kit => widget.safety.waitsFor == Access.kit;

  Future<void> _confirm() async {
    if (wait > 0) return;
    await attempt(() => confirmAccess(vault: widget.vault, kit: _kit ? _code.text : null, password: _password.text));
    if (mounted) await lookAtWait(widget.vault);
  }

  @override
  void dispose() {
    _code.dispose();
    _password.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final safety = widget.safety;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: 12,
      children: [
        Section(_kit ? t('sync.confirmKit') : t('sync.confirmPassword')),
        if (_kit) ...[
          Text(t('sync.haveKitId', {'vault': isolated(safety.vaultName), 'id': safety.kit})),
          KitField(controller: _code),
        ] else
          Text(t('page.newAccessAbout')),
        if (!_kit || safety.isStrict) PasswordField(controller: _password),
        if (problem case final error?)
          error == Problem.wrongCredential && _kit
              ? ProblemText.text(safety.isStrict ? t('errors.wrongKitAndPassword') : t('errors.wrongKit'))
              : ProblemText(error),
        BusyButton(
          text: wait > 0 ? t('lock.wait', {'number': wait}) : t('sync.confirm'),
          isBusy: isBusy,
          onPressed: wait > 0 ? null : _confirm,
        ),
      ],
    );
  }
}
