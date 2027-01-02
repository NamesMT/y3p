import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../app/follow.dart';
import '../../app/shell.dart';
import '../../rust/dart.dart';
import '../../rust/dart/safety.dart';
import '../../rust/problem.dart';
import '../../ui/parts.dart';
import '../../ui/texts.dart';
import '../vault/unlock.dart';

/// Nothing is saved until the user picks a state. Rust forgets both on lock.
class ChooseState extends StatefulWidget {
  const ChooseState({super.key, required this.vault});
  final VaultState vault;

  @override
  State<ChooseState> createState() => _ChooseStateState();
}

class _ChooseStateState extends State<ChooseState> with Follow, Try {
  States? _both;

  @override
  Future<void> read() async {
    try {
      final both = await states(vault: widget.vault.id);
      if (mounted) setState(() => _both = both);
    } catch (error) {
      if (mounted) {
        setState(() {
          _both = null;
          problem = error;
        });
      }
    }
  }

  List<Widget> _side(bool copy, int ms, StateView? view) => [
    Section(copy ? t('compare.secondCopy') : t('compare.database')),
    Text(t('compare.savedAt', {'date': momentText(ms, withSeconds: true)})),
    if (view == null)
      Text(t('compare.unreadable'))
    else ...[
      Text(
        [
          t('backup.codes', {'number': view.codes}),
          t('backup.passwords', {'number': view.passwords}),
          t('backup.tokens', {'number': view.tokens}),
        ].join(' · '),
      ),
      if (view.onlyHereCount > 0) ...[
        Text('${t('native.differences')} · ${view.onlyHereCount}'),
        for (final name in view.onlyHere) Text(isolated(name)),
      ],
      FilledButton(
        onPressed: isBusy ? null : () => attempt(() => takeState(vault: widget.vault.id, takesCopy: copy)),
        child: Text(copy ? t('compare.useCopy') : t('compare.useDatabase')),
      ),
    ],
  ];

  @override
  Widget build(BuildContext context) {
    final both = _both;
    if (both == null) return Unlock(vault: widget.vault, failure: problem);
    final two = widget.vault.two!;
    return FormPage(
      title: isolated(nameOf(widget.vault)),
      onBack: lock,
      children: [
        if (two.hereMs != null) Text(t('compare.chooseOne')),
        if (two.hereMs case final ms?) ..._side(false, ms, both.here),
        ..._side(true, two.copyMs, both.copy),
        if (problem case final error?) ProblemText(error),
      ],
    );
  }
}

class DamagePage extends StatefulWidget {
  const DamagePage({super.key, required this.problem, required this.retry});
  final Object problem;
  final Future<void> Function() retry;

  @override
  State<DamagePage> createState() => _DamagePageState();
}

class _DamagePageState extends State<DamagePage> with Try {
  Damage? _damage;

  @override
  void initState() {
    super.initState();
    unawaited(_inspect());
  }

  Future<void> _inspect({bool retry = false}) => attempt(() async {
    _damage = null;
    if (retry) await widget.retry();
    if (mounted) _damage = await damage();
  });

  Future<void> _replace() => attempt(() async {
    if (await ask(
      context,
      title: t('compare.replace'),
      text: t('compare.replaceAbout'),
      yes: t('compare.replace'),
      no: t('common.cancel'),
    )) {
      await replaceDatabase();
    }
  });

  @override
  Widget build(BuildContext context) => FormPage(
    title: t('native.cantOpen'),
    children: [
      Text(widget.problem == Problem.lostDatabase ? t('native.lost') : t('native.damagedDatabase')),
      OutlinedButton(onPressed: isBusy ? null : () => _inspect(retry: true), child: Text(t('common.tryAgain'))),
      if (_damage case final report?) ...[
        DamageReport(report: report),
        BusyButton(text: t('compare.replace'), isBusy: isBusy, onPressed: _replace),
      ],
      if (problem case final error?) ProblemText(error),
    ],
  );
}

class DamageReport extends StatelessWidget {
  const DamageReport({super.key, required this.report});
  final Damage report;

  @override
  Widget build(BuildContext context) => Column(
    crossAxisAlignment: CrossAxisAlignment.start,
    spacing: 12,
    children: [
      Text(t('compare.replaceAbout')),
      Text(t('native.aside')),
      if (!report.isListWhole) Warning(title: t('native.incomplete')),
      for (final (index, vault) in report.vaults.indexed)
        ..._loss(
          vault,
          isolated(
            vault.name ?? t('vault.unnamed', {'number': (vault.number ?? index + 1).toString().padLeft(2, '0')}),
          ),
        ),
    ],
  );

  List<Widget> _loss(DamagedVault vault, String name) => [
    Section(name),
    if (vault.savedMs case final saved?)
      Text(t('compare.savedAt', {'date': momentText(saved)}))
    else
      Warning(title: t('compare.lostVaults', {'vaults': name})),
    if (vault.lacksLast) Warning(title: t('compare.lostChanges', {'vaults': name})),
    if (vault.losesOldAccess) Warning(title: t('compare.lostAccess', {'vaults': name})),
  ];
}

class DamagedFiles extends StatefulWidget {
  const DamagedFiles({super.key});

  @override
  State<DamagedFiles> createState() => _DamagedFilesState();
}

class _DamagedFilesState extends State<DamagedFiles> with Try {
  List<DamagedFile> _files = const [];

  @override
  void initState() {
    super.initState();
    unawaited(attempt(_load));
  }

  Future<void> _load() async {
    _files = await damagedFiles();
  }

  String _name(DamagedFile file) => t('compare.numbered', {
    'name': file.isCopy ? t('compare.secondCopy') : t('compare.database'),
    'number': file.number,
  });

  Future<void> _delete(DamagedFile file) => attempt(() async {
    if (!await ask(
      context,
      title: _name(file),
      text: t('form.noUndo'),
      yes: t('vaults.delete'),
      no: t('common.cancel'),
    )) {
      return;
    }
    await deleteDamagedFile(isCopy: file.isCopy, number: file.number);
    await _load();
  });

  @override
  Widget build(BuildContext context) => FormPage(
    title: t('native.damagedFiles'),
    onBack: () => Navigator.pop(context),
    children: [
      Text(t('native.aside')),
      if (!isBusy && _files.isEmpty && problem == null) Text(t('field.none')),
      for (final file in _files) ...[
        Section(_name(file)),
        Text('${momentText(file.changedMs)} · ${file.bytes} B'),
        OutlinedButton(onPressed: isBusy ? null : () => _delete(file), child: Text(t('vaults.delete'))),
      ],
      if (problem case final error?) ProblemText(error),
    ],
  );
}
