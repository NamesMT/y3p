import 'dart:async';

import 'package:material_ui/material_ui.dart';

import 'entries.dart';
import 'follow.dart';
import 'form.dart';
import 'parts.dart';
import 'rust/dart/entries.dart';
import 'rust/problem.dart';
import 'system.dart';
import 'texts.dart';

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
  EntryValues? _shown;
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
        _shown = null;
      });
    } catch (_) {
      // It was locked meanwhile.
    }
  }

  Future<void> _try(Future<void> Function() work) async {
    setState(() => _problem = null);
    try {
      await work();
    } catch (problem) {
      if (mounted) setState(() => _problem = problem);
    }
  }

  Future<void> _show() => _try(() async {
    if (_shown != null) return setState(() => _shown = null);
    final values = await entryValues(vault: widget.vault, entry: widget.entry);
    if (mounted) setState(() => _shown = values);
  });

  Future<void> _edit() => _try(() async {
    final values = await entryValues(vault: widget.vault, entry: widget.entry);
    if (!mounted) return;
    await Navigator.of(context).push(
      MaterialPageRoute<void>(
        builder: (_) => EntryForm(
          vault: widget.vault,
          start: FormStart(entry: widget.entry, before: values),
        ),
      ),
    );
  });

  Future<void> _trash() => _try(() async {
    final bar = ScaffoldMessenger.of(context);
    final text = t('page.trashed', {'name': _entry!.name});
    // The page goes with the answer of `read`.
    await trashEntry(vault: widget.vault, entry: widget.entry);
    bar.showSnackBar(SnackBar(content: Text(text)));
  });

  @override
  Widget build(BuildContext context) {
    final entry = _entry;
    if (entry == null) return const Scaffold();
    final shown = _shown;
    final secret = switch (entry.kind) {
      Kind.password when entry.hasPassword => 'password',
      Kind.token => 'token',
      _ => null,
    };
    final canRead = !entry.isLocked && entry.kind != Kind.unknown;
    return FormPage(
      title: entry.name.isEmpty ? t('entry.noName') : entry.name,
      onBack: () => Navigator.of(context).pop(),
      actions: widget.readOnly
          ? const []
          : [
              if (canRead)
                IconButton(onPressed: _edit, icon: const Icon(Icons.edit_outlined), tooltip: t('entry.edit')),
              IconButton(onPressed: _trash, icon: const Icon(Icons.delete_outline), tooltip: t('entry.toTrash')),
            ],
      children: [
        if (entry.account case final account? when account.isNotEmpty) _Value(label: t('field.account'), text: account),
        if (!canRead) Hint(entry.isLocked ? t('locked.askUnnamed') : t('entry.newerSee')),
        if (canRead && entry.hasCode) ...[
          RunningCode(vault: widget.vault, entry: entry.id),
          OutlinedButton(
            onPressed: () => copyAndSay(context, widget.vault, entry, Secret.code),
            child: Text(t('entry.copyOneTime')),
          ),
        ],
        if (canRead && secret != null)
          FilledButton(
            onPressed: () =>
                copyAndSay(context, widget.vault, entry, secret == 'token' ? Secret.token : Secret.password),
            child: Text('${t('common.copy')} · ${t('entry.title', {'kind': secret})}'),
          ),
        if (canRead) OutlinedButton(onPressed: _show, child: Text(shown == null ? t('common.show') : t('common.hide'))),
        if (shown != null) ...[
          if (secret != null) _Value(label: t('entry.title', {'kind': secret}), text: shown.secret, isSecret: true),
          _Value(label: t('field.notes'), text: shown.notes.isEmpty ? t('entry.noNotes') : shown.notes),
        ],
        if (entry.websites.isNotEmpty) _Value(label: t('entry.fillsOn'), text: entry.websites.join('\n')),
        if (_problem case final problem?) ProblemText(problem),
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
  const _Value({required this.label, required this.text, this.isSecret = false});

  final String label;
  final String text;
  final bool isSecret;

  @override
  Widget build(BuildContext context) => Column(
    crossAxisAlignment: CrossAxisAlignment.start,
    children: [
      Text(label, style: TextStyle(color: Theme.of(context).colorScheme.onSurfaceVariant)),
      Text(text, style: TextStyle(fontSize: 16, fontFamily: isSecret ? 'monospace' : null)),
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
            Expanded(child: Text(entry.name.isEmpty ? t('entry.noName') : entry.name)),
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
