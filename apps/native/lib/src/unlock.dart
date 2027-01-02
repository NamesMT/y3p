import 'package:material_ui/material_ui.dart';

import 'parts.dart';
import 'rust/dart.dart';

class Unlock extends StatefulWidget {
  const Unlock({super.key, required this.vault});

  final String vault;

  @override
  State<Unlock> createState() => _UnlockState();
}

class _UnlockState extends State<Unlock> {
  final _password = TextEditingController();
  bool _isBusy = false;
  Object? _problem;

  Future<void> _unlock() async {
    if (_isBusy) return;
    setState(() {
      _isBusy = true;
      _problem = null;
    });
    try {
      // The list takes this place when Rust says that the vault is open.
      await unlock(vault: widget.vault, password: _password.text);
    } catch (problem) {
      if (mounted) setState(() => _problem = problem);
    }
    if (mounted) setState(() => _isBusy = false);
  }

  @override
  void dispose() {
    _password.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => FormPage(
    title: 'Unlock y3p',
    children: [
      PasswordField(controller: _password, onSubmitted: _unlock),
      if (_problem case final problem?) ProblemText(problem),
      FilledButton(onPressed: _isBusy ? null : _unlock, child: Text(_isBusy ? 'Unlocking…' : 'Unlock')),
    ],
  );
}
