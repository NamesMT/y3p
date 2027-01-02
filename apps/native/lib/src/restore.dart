import 'dart:typed_data';

import 'package:flutter/services.dart' show PlatformException;
import 'package:material_ui/material_ui.dart';

import 'parts.dart';
import 'rust/dart.dart';
import 'system.dart';

/// A vault from a backup, with its recovery kit.
class Restore extends StatefulWidget {
  const Restore({super.key, required this.deviceName, required this.onRestored, required this.onBack});

  final String deviceName;
  final ValueChanged<Restored> onRestored;
  final VoidCallback onBack;

  @override
  State<Restore> createState() => _RestoreState();
}

class _RestoreState extends State<Restore> {
  final _kit = TextEditingController();
  final _password = TextEditingController();
  Uint8List? _backup;
  bool _isBusy = false;
  Object? _problem;

  Future<void> _choose() async {
    try {
      final backup = await openFile();
      if (mounted && backup != null) {
        setState(() {
          _backup = backup;
          _problem = null;
        });
      }
    } on PlatformException catch (problem) {
      // The one from before would look as if it were this one.
      if (mounted) {
        setState(() {
          _backup = null;
          _problem = problem;
        });
      }
    }
  }

  Future<void> _restore() async {
    setState(() {
      _isBusy = true;
      _problem = null;
    });
    final onRestored = widget.onRestored;
    try {
      final restored = await restore(
        backup: _backup!,
        kit: _kit.text,
        password: _password.text,
        deviceName: widget.deviceName,
      );
      onRestored(restored);
    } catch (problem) {
      if (mounted) setState(() => _problem = problem);
    }
    if (mounted) setState(() => _isBusy = false);
  }

  @override
  void dispose() {
    _kit.dispose();
    _password.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => FormPage(
    title: 'Restore a vault',
    onBack: _isBusy ? null : widget.onBack,
    children: [
      const Text('Choose the backup file. Its name ends in .y3p. You also need the recovery kit from that time.'),
      OutlinedButton(
        onPressed: _isBusy ? null : _choose,
        child: Text(_backup == null ? 'Choose a backup file' : 'Backup file chosen'),
      ),
      PasswordField(controller: _kit, label: 'Code of the recovery kit'),
      PasswordField(controller: _password, label: 'Master password, for a strict kit'),
      if (_problem case final problem?) ProblemText(problem),
      FilledButton(
        onPressed: _isBusy || _backup == null ? null : _restore,
        child: Text(_isBusy ? 'Restoring…' : 'Restore'),
      ),
    ],
  );
}
