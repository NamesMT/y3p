import 'package:material_ui/material_ui.dart';

import 'rust/problem.dart';

/// A page with a few fields, in the middle of a large screen and scrolling on a small one.
class FormPage extends StatelessWidget {
  const FormPage({super.key, required this.title, required this.children});

  final String title;
  final List<Widget> children;

  @override
  Widget build(BuildContext context) => Scaffold(
    body: SafeArea(
      child: Center(
        child: SingleChildScrollView(
          padding: const EdgeInsets.all(24),
          child: ConstrainedBox(
            constraints: const BoxConstraints(maxWidth: 420),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              spacing: 16,
              children: [
                Semantics(header: true, child: Text(title, style: Theme.of(context).textTheme.headlineMedium)),
                ...children,
              ],
            ),
          ),
        ),
      ),
    ),
  );
}

class PasswordField extends StatelessWidget {
  const PasswordField({super.key, required this.controller, this.label = 'Master password', this.onSubmitted});

  final TextEditingController controller;
  final String label;
  final VoidCallback? onSubmitted;

  @override
  Widget build(BuildContext context) => TextField(
    controller: controller,
    obscureText: true,
    // No keyboard may learn it or send it away.
    enableSuggestions: false,
    autocorrect: false,
    enableIMEPersonalizedLearning: false,
    textInputAction: TextInputAction.done,
    decoration: InputDecoration(labelText: label),
    onSubmitted: (_) => onSubmitted?.call(),
  );
}

/// What went wrong. A screen reader says it when it appears.
class ProblemText extends StatelessWidget {
  const ProblemText(this.problem, {super.key});

  final Object problem;

  @override
  Widget build(BuildContext context) => Semantics(
    liveRegion: true,
    child: Text(switch (problem) {
      Problem.wrongCredential => 'This is not right. Check what you typed.',
      Problem.typingMistake => 'There is a typing mistake in the code.',
      Problem.damaged || Problem.unknownFormat => 'This file is not a y3p backup, or it is damaged.',
      Problem.hasVault => 'This vault is already here.',
      Problem.needsNewerVersion => 'This needs a newer version of y3p.',
      Problem.full => 'There is no space left on this device.',
      final Problem other => 'That did not work (${other.name}).',
      _ => 'That did not work.',
    }, style: TextStyle(color: Theme.of(context).colorScheme.error)),
  );
}
