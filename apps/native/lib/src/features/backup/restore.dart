import 'dart:typed_data';

import 'package:flutter/services.dart' show PlatformException;
import 'package:material_ui/material_ui.dart';

import '../../platform/files.dart';
import '../../rust/dart.dart';
import '../../rust/dart/keys.dart';
import '../../rust/dart/safety.dart';
import '../../rust/problem.dart';
import '../../ui/parts.dart';
import '../../ui/texts.dart';
import '../vault/unlock.dart';

/// A vault from a backup, with its recovery kit.
class Restore extends StatefulWidget {
  const Restore({
    super.key,
    required this.deviceName,
    required this.onRestored,
    required this.onCompare,
    required this.onBack,
  });

  final String deviceName;
  final void Function(String, List<int>) onCompare;

  /// With the kit, if the password was not typed
  final void Function(Restored restored, String? kit) onRestored;
  final VoidCallback onBack;

  @override
  State<Restore> createState() => _RestoreState();
}

class _RestoreState extends State<Restore> with Try {
  final _kit = TextEditingController();
  final _password = TextEditingController();
  late final _device = TextEditingController(text: widget.deviceName);
  Uint8List? _backup;
  String? _here;
  bool _isStrict = false;

  Future<void> _choose() => attempt(() async {
    try {
      final chosen = await openFile();
      if (chosen == null || !mounted) return;
      _backup = null;
      _here = null;
      _kit.clear();
      _password.clear();
      _isStrict = false;
      final owner = await backupOf(backup: chosen);
      if (owner.place == BackupPlace.removed) throw Problem.removed;
      if (owner.place == BackupPlace.here) _here = owner.vault;
      _backup = chosen;
    } on PlatformException {
      throw Problem.damaged;
    }
  });

  Future<void> _restore() => attempt(() async {
    final onRestored = widget.onRestored;
    final kit = _kit.text;
    final isStrict = await isStrictKit(kit: kit);
    if (!mounted) return;
    // It needs the password too, so it is asked for now.
    if (isStrict && !_isStrict) return setState(() => _isStrict = true);
    final restored = await restore(
      backup: _backup!,
      kit: kit,
      password: _password.text,
      deviceName: _device.text.trim(),
    );
    onRestored(restored, isStrict ? null : kit);
  });

  @override
  void dispose() {
    for (final field in [_kit, _password, _device]) {
      field.dispose();
    }
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => FormPage(
    title: t('start.restore'),
    onBack: isBusy ? null : widget.onBack,
    children: [
      Text(t('backup.chooseAbout')),
      if (_here != null) Text(t('native.hasVault')) else if (_backup != null) Text(t('native.chosen')),
      OutlinedButton.icon(
        onPressed: isBusy ? null : _choose,
        icon: const Icon(Icons.folder_open_outlined),
        label: Text(_backup == null ? t('backup.choose') : t('backup.chooseOther')),
      ),
      if (_here case final vault?)
        FilledButton(
          onPressed: isBusy ? null : () => widget.onCompare(vault, _backup!),
          child: Text(t('compare.compare')),
        )
      else if (_backup != null) ...[
        KitField(
          controller: _kit,
          onChanged: () => setState(() {
            _isStrict = false;
            problem = null;
          }),
        ),
        if (_isStrict) ...[
          Text(t('native.strictBackup')),
          PasswordField(
            controller: _password,
            autofocus: true,
            onChanged: () => setState(() => problem = null),
            onSubmitted: _restore,
          ),
        ],
        TextField(
          controller: _device,
          maxLength: 100,
          decoration: InputDecoration(labelText: t('common.deviceName'), counterText: ''),
        ),
      ],
      if (problem case final problem?)
        problem == Problem.wrongCredential ? ProblemText.text(t('native.wrongBackupKit')) : ProblemText(problem),
      if (_backup != null && _here == null) BusyButton(text: t('start.restore'), isBusy: isBusy, onPressed: _restore),
    ],
  );
}
