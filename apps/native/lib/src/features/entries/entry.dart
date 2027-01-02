import 'dart:async';

import 'package:material_ui/material_ui.dart' hide FormField;

import '../../app/follow.dart';
import '../../app/shell.dart';
import '../../platform/clipboard.dart';
import '../../rust/dart/entries.dart' hide EntryForm;
import '../../rust/problem.dart';
import '../../ui/parts.dart';
import '../../ui/texts.dart';
import '../../ui/tile.dart';
import 'changed.dart';
import 'entries.dart';
import 'form.dart';
import 'secret.dart';
import 'versions.dart';

/// One entry. Its secrets come here only when the user shows them.
class EntryPage extends StatefulWidget {
  const EntryPage({super.key, required this.vault, required this.entry, this.readOnly = false});
  final bool readOnly;

  final String vault;
  final String entry;

  @override
  State<EntryPage> createState() => _EntryPageState();
}

class _EntryPageState extends State<EntryPage> with Follow {
  Entry? _entry;

  Object? _problem;

  @override
  Future<void> read() async {
    try {
      final all = await entries(vault: widget.vault);
      if (!mounted) return;
      final entry = all.where((entry) => entry.id == widget.entry && !entry.inTrash).firstOrNull;
      // It was erased, or put in the trash.
      if (entry == null) return Navigator.of(context).pop();
      setState(() {
        _entry = entry;
      });
    } catch (_) {
      // It was locked meanwhile.
    }
  }

  Future<void> _try(Future<void> Function() work, {bool moving = false}) async {
    setState(() {
      _problem = null;
      _moveFailed = moving;
    });
    try {
      await work();
    } catch (problem) {
      if (mounted) setState(() => _problem = problem);
    }
  }

  Future<void> _edit() => Navigator.of(context).push(
    MaterialPageRoute<void>(
      builder: (_) => EntryForm.edit(vault: widget.vault, entry: widget.entry),
    ),
  );

  Widget _codes(List<RecoveryCode> codes) => Column(
    children: [
      Text(t('entry.codesLeft', {'left': codes.where((code) => !code.used).length})),
      for (final code in codes)
        CheckboxListTile(
          contentPadding: EdgeInsets.zero,
          title: SecretText(code.text),
          subtitle: Text(t('entry.codeUsed')),
          value: code.used,
          onChanged: widget.readOnly
              ? null
              : (used) =>
                    _try(() => markRecoveryCode(vault: widget.vault, entry: widget.entry, code: code.id, used: used!)),
          secondary: IconButton(
            icon: const Icon(Icons.copy_outlined),
            tooltip: t('common.copy'),
            onPressed: () => _try(() async {
              await copyRecoveryCode(widget.vault, widget.entry, code.id);
              if (mounted) {
                ScaffoldMessenger.of(context)
                    .showSnackBar(SnackBar(content: Text(t('entry.copied', {'kind': 'code'}))));
              }
            }),
          ),
        ),
    ],
  );

  bool _moving = false;
  bool _moveFailed = false;

  Future<void> _move(Entry entry) async {
    if (_moving) return;
    final others = Shell.of(context).vaults.where((v) => v.id != widget.vault && v.isOpen).toList();
    final to = await showDialog<String>(
      context: context,
      useRootNavigator: false,
      builder: (context) => SimpleDialog(
        title: Text(
          entry.name.isEmpty ? t('page.moveTitleUnnamed') : t('page.moveTitle', {'name': isolated(entry.name)}),
        ),
        children: [
          Padding(
            padding: const EdgeInsets.symmetric(horizontal: 24, vertical: 8),
            child: Text(others.isEmpty ? t('page.moveLocked') : t('page.moveAbout')),
          ),
          for (final vault in others)
            SimpleDialogOption(onPressed: () => Navigator.pop(context, vault.id), child: Text(nameOf(vault))),
          SimpleDialogOption(onPressed: () => Navigator.pop(context), child: Text(t('common.cancel'))),
        ],
      ),
    );
    if (to == null || !mounted) return;
    final bar = ScaffoldMessenger.of(context);
    final target = isolated(nameOf(others.firstWhere((v) => v.id == to)));
    setState(() => _moving = true);
    await _try(() async {
      final result = await moveEntry(vault: widget.vault, entry: entry.id, to: to);
      final moved = result.trashed
          ? t('page.movedUnnamed', {'vault': target})
          : t('page.movedHalfUnnamed', {'vault': target});
      if (bar.mounted) {
        bar.showSnackBar(SnackBar(content: Text(result.conflicts ? t('page.movedConflict', {'moved': moved}) : moved)));
      }
    }, moving: true);
    if (mounted) setState(() => _moving = false);
  }

  Future<void> _trash() async {
    final entry = _entry!;
    if (entry.sitePasskey != null) {
      final isSure = await ask(
        context,
        title: t('entry.toTrash'),
        text: t('sitePasskeys.trashHasPasskey'),
        yes: t('entry.toTrash'),
        no: t('common.cancel'),
      );
      if (!isSure || !mounted) return;
    }
    await _try(() async {
      final bar = ScaffoldMessenger.of(context);
      final text = t('page.trashed', {'name': entry.name});
      // The page goes with the answer of `read`.
      await trashEntry(vault: widget.vault, entry: widget.entry);
      bar.showSnackBar(SnackBar(content: Text(text)));
    });
  }

  @override
  Widget build(BuildContext context) {
    final entry = _entry;
    if (entry == null) return const Scaffold();
    final canRead = !entry.isLocked && entry.kind != Kind.unknown;
    final vault = widget.vault;
    final secret = entry.kind == Kind.token
        ? Secret.token
        : entry.hasPassword
        ? Secret.password
        : null;
    Widget value(String label, FormField field) => SecretView<String>(
      label: label,
      showLabel: t('entry.showWhat', {'what': label}),
      hideLabel: t('entry.hideWhat', {'what': label}),
      version: entry.changedMs,
      read: () => entrySecret(vault: vault, entry: entry.id, what: field),
      builder: (_, text) => SecretText(text.isEmpty ? t('field.empty') : text),
    );
    return FormPage(
      title: entry.name.isEmpty ? t('entry.noName') : entry.name,
      picture: EntryTile(name: entry.name, icon: entry.icon, hue: entry.hue),
      onBack: () => Navigator.of(context).pop(),
      actions: widget.readOnly
          ? const []
          : [
              if (canRead)
                IconButton(onPressed: _edit, icon: const Icon(Icons.edit_outlined), tooltip: t('entry.edit')),
              IconButton(onPressed: _trash, icon: const Icon(Icons.delete_outline), tooltip: t('entry.toTrash')),
            ],
      children: [
        if (entry.account case final account? when account.isNotEmpty)
          _Value(label: entry.kind == Kind.token ? t('field.usedFor') : t('field.account'), text: account),
        if (entry.expiresOn case final day?) Text(expiry(day)),
        if (entry.kind == Kind.unknown) Hint(t('entry.newerSee')),
        if (entry.isLocked) Hint(t('locked.askAbout')),
        if (entry.partlyLocked) Warning(title: t('locked.partly'), text: t('locked.partlyAbout')),
        if (canRead && entry.hasCode) ...[
          SecretView<bool>(
            showLabel: t('entry.showOneTime'),
            hideLabel: t('entry.hideOneTime'),
            label: t('field.oneTimeCode'),
            read: () async => true,
            builder: (_, _) => RunningCode(key: ValueKey(entry.changedMs), vault: vault, entry: entry.id),
          ),
          OutlinedButton(
            onPressed: () => copyAndSay(context, vault, entry, Secret.code),
            child: Text(t('entry.copyOneTime')),
          ),
        ],
        if (canRead && secret != null) ...[
          value(nameOfSecret(entry.kind), FormField.secret),
          FilledButton(onPressed: () => copyAndSay(context, vault, entry, secret), child: Text(t('common.copy'))),
        ],
        if (canRead && entry.hasRecoveryCodes)
          SecretView<List<RecoveryCode>>(
            label: t('field.siteRecoveryCodes'),
            showLabel: t('entry.showRecoveryCodes'),
            hideLabel: t('entry.hideRecoveryCodes'),
            version: entry,
            read: () => recoveryCodes(vault: vault, entry: entry.id),
            builder: (_, codes) => _codes(codes),
          ),
        if (canRead) value(t('field.notes'), FormField.notes),
        if (entry.sitePasskey case final passkey?) ...[
          _Value(
            label: t('sitePasskeys.inEntry'),
            text: [
              passkey.rpId,
              if (passkey.userName.isNotEmpty) passkey.userName,
              t('sitePasskeys.createdOn', {'date': momentText(passkey.createdMs)}),
            ].join('\n'),
          ),
          if (passkey.isUnknown) Hint(t('sitePasskeys.unreadable')),
        ],
        if (entry.websites.isNotEmpty)
          _Value(label: t('entry.fillsOn'), text: entry.websites.map(websiteText).join('\n')),
        if (entry.changedMs case final ms?)
          _Value(
            label: t('entry.lastChanged'),
            text: entry.changedOn == null
                ? momentText(ms)
                : t('entry.changedOn', {'date': momentText(ms), 'device': entry.changedOn}),
          ),
        if (entry.hasConflicts) Hint(t('entry.conflictAbout')),
        if (entry.kind != Kind.unknown)
          OutlinedButton(
            onPressed: () => Navigator.push(
              context,
              MaterialPageRoute<void>(
                builder: (_) => VersionsPage(vault: vault, entry: entry, readOnly: widget.readOnly),
              ),
            ),
            child: Text(
              entry.isLocked
                  ? t('common.show')
                  : entry.hasConflicts
                  ? t('entry.compare')
                  : t('entry.earlierVersions'),
            ),
          ),
        if (!widget.readOnly && canRead && Shell.of(context).vaults.length > 1)
          OutlinedButton(onPressed: _moving ? null : () => _move(entry), child: Text(t('entry.toVault'))),
        if (_problem == Problem.maybeSaved && _moveFailed)
          ProblemText.text(t('page.moveUnknown'))
        else if (_problem case final problem?)
          ProblemText(problem),
      ],
    );
  }
}

/// Says whether it worked.
Future<void> copyAndSay(BuildContext context, String vault, Entry entry, Secret what) async {
  final bar = ScaffoldMessenger.of(context);
  String text;
  try {
    await copySecret(vault, entry.id, what);
    text = t('entry.copied', {'kind': what.name});
  } catch (_) {
    text = t('entry.copyFailed', {'kind': what.name});
  }
  bar
    ..hideCurrentSnackBar()
    ..showSnackBar(SnackBar(content: Text(text), duration: const Duration(seconds: 2)));
}

class _Value extends StatelessWidget {
  const _Value({required this.label, required this.text});

  final String label;
  final String text;

  @override
  Widget build(BuildContext context) => Column(
    crossAxisAlignment: CrossAxisAlignment.start,
    children: [
      Text(label, style: TextStyle(color: Theme.of(context).colorScheme.onSurfaceVariant)),
      Text(text, style: const TextStyle(fontSize: 16)),
    ],
  );
}

/// What was deleted. It stays here until the user erases it.
class TrashPage extends StatefulWidget {
  const TrashPage({super.key, required this.vault});

  final String vault;

  @override
  State<TrashPage> createState() => _TrashPageState();
}

class _TrashPageState extends State<TrashPage> with Follow {
  List<Entry> _all = const [];
  Object? _problem;

  @override
  Future<void> read() async {
    try {
      final all = await entries(vault: widget.vault);
      if (mounted) setState(() => _all = all.where((entry) => entry.inTrash).toList());
    } catch (_) {
      // It was locked meanwhile.
    }
  }

  Future<void> _try(Future<void> Function() work) async {
    setState(() => _problem = null);
    try {
      await work();
    } catch (problem) {
      // Somebody else was faster.
      if (mounted && problem != Problem.notFound) setState(() => _problem = problem);
    }
  }

  Future<void> _erase(Entry entry) async {
    final isSure = await ask(
      context,
      title: t('trash.eraseTitle', {'number': 1}),
      text: t('trash.eraseAbout'),
      yes: t('trash.erase', {'number': 1}),
      no: t('trash.keep'),
    );
    if (isSure) await _try(() => eraseEntry(vault: widget.vault, entry: entry.id));
  }

  @override
  Widget build(BuildContext context) => FormPage(
    title: t('trash.title'),
    onBack: () => Navigator.of(context).pop(),
    children: [
      if (_all.isEmpty) Text(t('trash.empty')),
      if (_problem case final problem?) ProblemText(problem),
      for (final entry in _all)
        Row(
          children: [
            EntryTile(name: entry.name, icon: entry.icon, hue: entry.hue),
            const SizedBox(width: 8),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text([entry.name.isEmpty ? t('entry.noName') : entry.name, ?entry.account].join('\n')),
                  if (entry.sitePasskey != null) Text(t('sitePasskeys.trashText')),
                ],
              ),
            ),
            TextButton(
              onPressed: () => _try(() => putBackEntry(vault: widget.vault, entry: entry.id)),
              child: Text(t('common.putBack')),
            ),
            IconButton(
              onPressed: () => _erase(entry),
              icon: const Icon(Icons.delete_forever_outlined),
              tooltip: t('trash.eraseOne', {'name': entry.name}),
            ),
          ],
        ),
    ],
  );
}
