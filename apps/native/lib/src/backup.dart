import 'dart:async';

import 'package:material_ui/material_ui.dart';

import 'follow.dart';
import 'kit.dart';
import 'parts.dart';
import 'rust/dart.dart';
import 'system.dart';
import 'texts.dart';

/// What is missing before the vault could come back, or nothing.
String? dangerOf(Safety safety) => switch (safety) {
  Safety(hasKit: false) => t('common.saveKit'),
  Safety(backupMs: null) => t('backup.none'),
  Safety(missing: null) => t('common.exportNew'),
  Safety(:final int missing) when missing > 0 => t('backup.changesBehind', {'number': missing}),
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
      if (mounted) setState(() => _safety = now);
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
    final Safety(:kit, :hasKit, :backupMs, :missing, :isStrict) = now;
    final day = backupMs == null ? '' : dateText(backupMs);
    return FormPage(
      title: t('backup.title'),
      step: isolated(now.vaultName),
      onBack: isBusy ? null : () => Navigator.of(context).pop(),
      children: [
        if (!hasKit)
          Warning(
            title: t('backup.noKitTitle'),
            text: kit == null ? t('backup.noKitAbout') : t('backup.kitNotSaved', {'kit': kit}),
          )
        else ...[
          if (dangerOf(now) case final danger?)
            Warning(
              title: danger,
              text: backupMs == null
                  ? t('backup.onlyKit', {'kit': kit!})
                  : missing == null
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
      ],
    );
  }
}
