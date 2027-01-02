import 'dart:async';

import 'package:material_ui/material_ui.dart';

import 'entries.dart';
import 'follow.dart';
import 'form.dart';
import 'parts.dart';
import 'rust/dart.dart';
import 'rust/problem.dart';
import 'system.dart';

/// One entry. Its secrets come here only when the user shows them.
class EntryPage extends StatefulWidget {
  const EntryPage({super.key, required this.vault, required this.entry});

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
    // The page goes with the answer of `read`.
    await trashEntry(vault: widget.vault, entry: widget.entry);
    bar.showSnackBar(const SnackBar(content: Text('Moved to the trash.')));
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
      title: entry.name.isEmpty ? 'No name' : entry.name,
      onBack: () => Navigator.of(context).pop(),
      actions: [
        if (canRead) IconButton(onPressed: _edit, icon: const Icon(Icons.edit_outlined), tooltip: 'Edit'),
        IconButton(onPressed: _trash, icon: const Icon(Icons.delete_outline), tooltip: 'Move to trash'),
      ],
      children: [
        if (entry.account case final account? when account.isNotEmpty) _Value(label: 'Account', text: account),
        if (!canRead)
          Hint(
            entry.isLocked
                ? 'This entry has the extra lock. This version can’t open it yet.'
                : 'Made by a newer version of y3p. Update y3p to see and edit this entry.',
          ),
        if (canRead && entry.hasCode) ...[
          RunningCode(vault: widget.vault, entry: entry.id),
          OutlinedButton(
            onPressed: () => copyAndSay(context, widget.vault, entry, Secret.code),
            child: const Text('Copy code'),
          ),
        ],
        if (canRead && secret != null)
          FilledButton(
            onPressed: () =>
                copyAndSay(context, widget.vault, entry, secret == 'token' ? Secret.token : Secret.password),
            child: Text('Copy $secret'),
          ),
        if (canRead)
          OutlinedButton(
            onPressed: _show,
            child: Text(shown == null ? (secret == null ? 'Show notes' : 'Show $secret and notes') : 'Hide'),
          ),
        if (shown != null) ...[
          if (secret != null)
            _Value(label: secret == 'token' ? 'Token' : 'Password', text: shown.secret, isSecret: true),
          _Value(label: 'Notes', text: shown.notes.isEmpty ? 'No notes' : shown.notes),
        ],
        if (entry.websites.isNotEmpty) _Value(label: 'Can be filled on', text: entry.websites.join('\n')),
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
    text = switch (what) {
      Secret.code => 'Code copied.',
      Secret.password => 'Password copied.',
      Secret.token => 'Token copied.',
    };
  } catch (_) {
    text = 'This could not be copied.';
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
      title: 'Erase ${entry.name}?',
      text: 'It is gone for good then, with its earlier versions.',
      yes: 'Erase',
      no: 'Keep it',
    );
    if (isSure) await _try(() => eraseEntry(vault: widget.vault, entry: entry.id));
  }

  @override
  Widget build(BuildContext context) => FormPage(
    title: 'Trash',
    onBack: () => Navigator.of(context).pop(),
    children: [
      if (_all.isEmpty) const Text('The trash is empty.'),
      if (_problem case final problem?) ProblemText(problem),
      for (final entry in _all)
        Row(
          children: [
            Expanded(child: Text(entry.name.isEmpty ? 'No name' : entry.name)),
            TextButton(
              onPressed: () => _try(() => putBackEntry(vault: widget.vault, entry: entry.id)),
              child: const Text('Put back'),
            ),
            IconButton(
              onPressed: () => _erase(entry),
              icon: const Icon(Icons.delete_forever_outlined),
              tooltip: 'Erase ${entry.name}',
            ),
          ],
        ),
    ],
  );
}
