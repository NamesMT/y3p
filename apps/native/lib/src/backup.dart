import 'dart:async';

import 'package:material_ui/material_ui.dart';

import 'follow.dart';
import 'kit.dart';
import 'parts.dart';
import 'rust/dart.dart';
import 'system.dart';

/// What is missing before the vault could come back, or nothing.
String? dangerOf(Safety safety) => switch (safety) {
  Safety(hasKit: false) => 'Save a recovery kit',
  Safety(backupMs: null) => 'Not backed up',
  Safety(missing: null) => 'Export a new backup',
  Safety(:final int missing) when missing > 0 => '$missing ${missing == 1 ? 'change' : 'changes'} not in your backup',
  _ => null,
};

/// The recovery kit, and the file that it opens.
class BackupPage extends StatefulWidget {
  const BackupPage({super.key, required this.vault});

  final String vault;

  @override
  State<BackupPage> createState() => _BackupPageState();
}

class _BackupPageState extends State<BackupPage> with Follow {
  Safety? _safety;
  bool _isBusy = false;
  bool _isSaved = false;
  Object? _problem;

  @override
  Future<void> read() async {
    try {
      final now = await safety(vault: widget.vault);
      if (mounted) setState(() => _safety = now);
    } catch (_) {
      // It was locked meanwhile.
    }
  }

  Future<void> _export(String kit) async {
    final now = DateTime.now();
    String two(int number) => number.toString().padLeft(2, '0');
    final day = '${now.year}-${two(now.month)}-${two(now.day)}';
    setState(() {
      _isBusy = true;
      _isSaved = false;
      _problem = null;
    });
    try {
      final place = await createFile('y3p-$day-${two(now.hour)}${two(now.minute)}-$kit.y3p');
      if (place != null) {
        final written = await writeFile(place, await startBackup(vault: widget.vault));
        await finishBackup(vault: widget.vault, read: written);
        if (mounted) setState(() => _isSaved = true);
      }
    } catch (problem) {
      if (mounted) setState(() => _problem = problem);
    }
    if (mounted) setState(() => _isBusy = false);
  }

  void _makeKit() {
    final navigator = Navigator.of(context);
    unawaited(
      navigator.push(
        MaterialPageRoute<void>(
          builder: (_) => KitSteps(vault: widget.vault, onDone: navigator.pop),
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    final now = _safety;
    if (now == null) return const Scaffold();
    final Safety(:kit, :hasKit, :backupMs) = now;
    final day = backupMs == null
        ? null
        : MaterialLocalizations.of(context).formatMediumDate(DateTime.fromMillisecondsSinceEpoch(backupMs));
    return FormPage(
      title: 'Backup and recovery',
      step: now.vaultName,
      onBack: () => Navigator.of(context).pop(),
      children: [
        if (!hasKit)
          Warning(
            title: 'Save a recovery kit first',
            text: kit == null
                ? 'Without a kit, a backup opens only on this device, not even with your master password elsewhere.'
                : 'Kit $kit was made, but you did not confirm that you saved it. Make a new one.',
          )
        else ...[
          Text('You have kit $kit${now.isStrict ? ', a strict one. It also needs your master password' : ''}.'),
          if (dangerOf(now) case final danger?)
            Warning(
              title: danger,
              text: day == null
                  ? 'This vault is only on this device. If the device is lost or y3p is uninstalled, it is gone.'
                  : 'Your last backup is from $day. What is new since then is only on this device.',
            )
          else
            Text('Everything is in your backup from $day.'),
        ],
        if (_isSaved)
          const Hint(
            'Backup saved. y3p has read it back, and it is complete. Now put the file somewhere else than on this '
            'device, and not beside your kit.',
          ),
        if (_problem case final problem?) ProblemText(problem, other: 'The backup was not saved.'),
        if (hasKit) ...[
          FilledButton(
            onPressed: _isBusy ? null : () => _export(kit!),
            child: Text(_isBusy ? 'Saving…' : 'Export encrypted backup'),
          ),
          OutlinedButton(onPressed: _isBusy ? null : _makeKit, child: const Text('Make a new kit')),
        ] else
          FilledButton(onPressed: _makeKit, child: const Text('Make a recovery kit')),
      ],
    );
  }
}
