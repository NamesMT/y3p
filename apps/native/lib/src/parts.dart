import 'package:material_ui/material_ui.dart';

import 'rust/problem.dart';

/// A page with a few fields, in the middle of a large screen and scrolling on a small one.
class FormPage extends StatelessWidget {
  const FormPage({
    super.key,
    required this.title,
    this.step,
    this.onBack,
    this.actions = const [],
    required this.children,
  });

  final String title;

  /// A line above the title
  final String? step;

  /// For the arrow and for going back with Android. Without it, neither leaves the page.
  final VoidCallback? onBack;
  final List<Widget> actions;
  final List<Widget> children;

  @override
  Widget build(BuildContext context) {
    final onBack = this.onBack;
    final texts = Theme.of(context).textTheme;
    final quiet = Theme.of(context).colorScheme.onSurfaceVariant;
    final content = SingleChildScrollView(
      padding: const EdgeInsets.all(24),
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 420),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          spacing: 16,
          children: [
            if (step case final step?) Text(step, style: TextStyle(color: quiet)),
            Semantics(header: true, child: Text(title, style: texts.headlineMedium)),
            ...children,
          ],
        ),
      ),
    );
    final hasBar = onBack != null || actions.isNotEmpty;
    final page = Scaffold(
      appBar: hasBar
          ? AppBar(
              automaticallyImplyLeading: false,
              leading: onBack == null ? null : BackButton(onPressed: onBack),
              actions: actions,
            )
          : null,
      body: SafeArea(
        child: hasBar ? Align(alignment: Alignment.topCenter, child: content) : Center(child: content),
      ),
    );
    if (onBack == null) return page;
    return PopScope(
      canPop: false,
      onPopInvokedWithResult: (didPop, _) {
        if (!didPop) onBack();
      },
      child: page,
    );
  }
}

/// Asks before something that can't be taken back. Closing it is a no.
Future<bool> ask(
  BuildContext context, {
  required String title,
  required String text,
  required String yes,
  required String no,
}) async {
  final answer = await showDialog<bool>(
    context: context,
    // Or it would stay after a lock.
    useRootNavigator: false,
    builder: (context) => AlertDialog(
      title: Text(title),
      content: Text(text),
      actions: [
        TextButton(onPressed: () => Navigator.of(context).pop(true), child: Text(yes)),
        TextButton(autofocus: true, onPressed: () => Navigator.of(context).pop(false), child: Text(no)),
      ],
    ),
  );
  return answer ?? false;
}

/// Less important than the rest.
class Hint extends StatelessWidget {
  const Hint(this.text, {super.key});

  final String text;

  @override
  Widget build(BuildContext context) => Semantics(
    liveRegion: true,
    child: Text(text, style: TextStyle(color: Theme.of(context).colorScheme.onSurfaceVariant)),
  );
}

/// Something can get lost.
class Warning extends StatelessWidget {
  const Warning({super.key, required this.title, this.text, this.onPressed, this.button});

  final String title;
  final String? text;
  final VoidCallback? onPressed;
  final String? button;

  @override
  Widget build(BuildContext context) {
    final colours = Theme.of(context).colorScheme;
    return Semantics(
      liveRegion: true,
      child: Material(
        color: colours.surface,
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(14),
          side: BorderSide(color: colours.error),
        ),
        child: Padding(
          padding: const EdgeInsets.all(16),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            spacing: 4,
            children: [
              Text(title, style: const TextStyle(fontWeight: FontWeight.w600)),
              if (text case final text?) Text(text),
              if (button case final button?)
                Align(
                  alignment: Alignment.centerRight,
                  child: TextButton(onPressed: onPressed, child: Text(button)),
                ),
            ],
          ),
        ),
      ),
    );
  }
}

/// The vaults cannot be opened at all. They stay as they are.
class Failed extends StatelessWidget {
  const Failed({super.key, required this.problem, required this.onRetry});

  final Object problem;
  final VoidCallback onRetry;

  @override
  Widget build(BuildContext context) => FormPage(
    title: 'y3p can’t open your vaults',
    children: [
      ProblemText(problem),
      const Text('Nothing was changed or deleted.'),
      FilledButton(onPressed: onRetry, child: const Text('Try again')),
    ],
  );
}

/// A backup takes removals back: `spec/merging.md`, section 10.
class CameBack extends StatelessWidget {
  const CameBack({super.key, required this.devices, required this.onRead});

  final List<String> devices;
  final VoidCallback onRead;

  @override
  Widget build(BuildContext context) => FormPage(
    title: 'Look at your devices',
    children: [
      const Text('These devices were removed from the vault, and can come back with the next sync:'),
      for (final name in devices) Text(name.isEmpty ? 'A device without a name' : name),
      const Text('After that, remove those that don’t belong there.'),
      FilledButton(onPressed: onRead, child: const Text('OK')),
    ],
  );
}

class PasswordField extends StatefulWidget {
  const PasswordField({
    super.key,
    required this.controller,
    this.label = 'Master password',
    this.hint,
    this.error,
    this.isShown,
    this.onShown,
    this.onChanged,
    this.onSubmitted,
  });

  final TextEditingController controller;
  final String label;
  final String? hint;
  final String? error;

  /// If two fields are shown together. Otherwise the field keeps it.
  final bool? isShown;
  final ValueChanged<bool>? onShown;
  final VoidCallback? onChanged;
  final VoidCallback? onSubmitted;

  @override
  State<PasswordField> createState() => _PasswordFieldState();
}

class _PasswordFieldState extends State<PasswordField> {
  bool _isShown = false;

  @override
  Widget build(BuildContext context) {
    final isShown = widget.isShown ?? _isShown;
    return TextField(
      controller: widget.controller,
      obscureText: !isShown,
      // No keyboard may learn it or send it away.
      enableSuggestions: false,
      autocorrect: false,
      enableIMEPersonalizedLearning: false,
      textInputAction: TextInputAction.done,
      decoration: InputDecoration(
        labelText: widget.label,
        helperText: widget.hint,
        helperMaxLines: 6,
        errorText: widget.error,
        errorMaxLines: 4,
        suffixIcon: IconButton(
          onPressed: () {
            final onShown = widget.onShown;
            onShown == null ? setState(() => _isShown = !isShown) : onShown(!isShown);
          },
          icon: Icon(isShown ? Icons.visibility_off_outlined : Icons.visibility_outlined),
          tooltip: isShown ? 'Hide' : 'Show',
        ),
      ),
      onChanged: (_) => widget.onChanged?.call(),
      onSubmitted: (_) => widget.onSubmitted?.call(),
    );
  }
}

/// What went wrong. A screen reader says it when it appears.
class ProblemText extends StatelessWidget {
  const ProblemText(this.problem, {super.key, this.other = 'That did not work.'});

  final Object problem;

  /// If there is nothing better to say
  final String other;

  @override
  Widget build(BuildContext context) => Semantics(
    liveRegion: true,
    child: Text(switch (problem) {
      Problem.wrongCredential => 'This is not right. Check what you typed.',
      Problem.typingMistake => 'There is a typing mistake in the code.',
      Problem.damaged || Problem.unknownFormat => 'This file is not a y3p backup, or it is damaged.',
      Problem.hasVault => 'This vault is already here.',
      Problem.needsNewerVersion => 'This needs a newer version of y3p.',
      Problem.damagedDatabase => 'The file with your vaults is damaged.',
      Problem.newerDatabase => 'A newer version of y3p has changed your vaults. Update y3p.',
      Problem.twoStates => 'Two different states of this vault were found. This version can’t open it yet.',
      Problem.full => 'There is no space left on this device.',
      Problem.passwordTooShort => 'This password is too short.',
      Problem.maybeSaved => 'The storage failed. Perhaps it was saved: look at the list first.',
      Problem.notFound => 'This is not there any more.',
      final Problem problem => '$other (${problem.name})',
      _ => other,
    }, style: TextStyle(color: Theme.of(context).colorScheme.error)),
  );
}
