import 'package:material_ui/material_ui.dart';

import '../rust/problem.dart';
import 'look.dart';
import 'texts.dart';

/// A page with a few fields, in the middle of a large screen and scrolling on a small one.
class FormPage extends StatelessWidget {
  const FormPage({
    super.key,
    required this.title,
    this.step,
    this.onBack,
    this.actions = const [],
    this.picture,
    this.bottom,
    required this.children,
  });

  final String title;

  /// Beside the title
  final Widget? picture;

  /// Always in sight, also above the keyboard
  final Widget? bottom;

  /// A line above the title
  final String? step;

  /// For the arrow and for going back with the system. Without it, neither leaves the page.
  final VoidCallback? onBack;
  final List<Widget> actions;
  final List<Widget> children;

  @override
  Widget build(BuildContext context) {
    final onBack = this.onBack;
    final texts = Theme.of(context).textTheme;
    final quiet = Theme.of(context).colorScheme.onSurfaceVariant;
    final hasBar = onBack != null || actions.isNotEmpty;
    final content = SingleChildScrollView(
      padding: EdgeInsets.fromLTRB(24, hasBar ? 8 : 24, 24, 24),
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 420),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          spacing: 16,
          children: [
            if (step case final step?) Text(step, style: TextStyle(color: quiet)),
            Row(
              spacing: 12,
              children: [
                ?picture,
                Expanded(
                  child: Semantics(header: true, child: Text(title, style: texts.headlineMedium)),
                ),
              ],
            ),
            ...children,
          ],
        ),
      ),
    );
    final place = hasBar ? Align(alignment: Alignment.topCenter, child: content) : Center(child: content);
    final page = Scaffold(
      appBar: hasBar
          ? AppBar(
              automaticallyImplyLeading: false,
              leading: onBack == null ? null : BackButton(onPressed: onBack),
              actions: actions,
            )
          : null,
      body: SafeArea(
        child: bottom == null
            ? place
            : Column(
                children: [
                  Expanded(child: place),
                  ConstrainedBox(
                    constraints: const BoxConstraints(maxWidth: 420),
                    child: Padding(
                      padding: const EdgeInsets.fromLTRB(24, 8, 24, 8),
                      child: SizedBox(width: double.infinity, child: bottom),
                    ),
                  ),
                ],
              ),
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

/// Something can get lost. Or, if it [isQuiet], the user only has to know it.
class Warning extends StatelessWidget {
  const Warning({
    super.key,
    required this.title,
    this.text,
    this.onPressed,
    this.button,
    this.child,
    this.isQuiet = false,
  });

  final String title;
  final String? text;
  final VoidCallback? onPressed;
  final String? button;

  /// What else belongs to it
  final Widget? child;
  final bool isQuiet;

  @override
  Widget build(BuildContext context) {
    final colours = Theme.of(context).colorScheme;
    return Semantics(
      liveRegion: true,
      child: Material(
        color: colours.surface,
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(Shapes.of(context).corner),
          side: BorderSide(color: isQuiet ? colours.outlineVariant : colours.error),
        ),
        child: Padding(
          padding: const EdgeInsets.all(16),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            spacing: 4,
            children: [
              Text(title, style: const TextStyle(fontWeight: FontWeight.w600)),
              if (text case final text?) Text(text),
              ?child,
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
    title: t('native.cantOpen'),
    children: [
      ProblemText(problem),
      Text(t('native.nothingLost')),
      FilledButton(onPressed: onRetry, child: Text(t('common.tryAgain'))),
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
    title: t('native.cameBack'),
    children: [
      Text(t('native.cameBackAbout')),
      for (final name in devices) Text(name.isEmpty ? t('native.noDeviceName') : isolated(name)),
      Text(t('native.cameBackNext')),
      FilledButton(onPressed: onRead, child: Text(t('common.gotIt'))),
    ],
  );
}

class PasswordField extends StatefulWidget {
  const PasswordField({
    super.key,
    required this.controller,
    this.label,
    this.hint,
    this.error,
    this.isShown,
    this.onShown,
    this.placeholder,
    this.onChanged,
    this.onSubmitted,
    this.autofocus = false,
  });

  final TextEditingController controller;

  /// Nothing for the master password
  final String? label;
  final String? hint;
  final String? error;

  /// If two fields are shown together. Otherwise the field keeps it.
  final bool? isShown;
  final ValueChanged<bool>? onShown;

  /// While nothing is typed
  final String? placeholder;
  final VoidCallback? onChanged;
  final VoidCallback? onSubmitted;
  final bool autofocus;

  @override
  State<PasswordField> createState() => _PasswordFieldState();
}

class _PasswordFieldState extends State<PasswordField> {
  bool _isShown = false;

  @override
  Widget build(BuildContext context) {
    final isShown = widget.isShown ?? _isShown;
    final field = TextField(
      controller: widget.controller,
      autofocus: widget.autofocus,
      obscureText: !isShown,
      contextMenuBuilder: pasteMenu,
      // No keyboard may learn it or send it away.
      enableSuggestions: false,
      autocorrect: false,
      enableIMEPersonalizedLearning: false,
      textInputAction: TextInputAction.done,
      decoration: InputDecoration(
        labelText: widget.label ?? t('common.masterPassword'),
        hintText: widget.placeholder,
        floatingLabelBehavior: widget.placeholder == null ? null : FloatingLabelBehavior.always,
        helperText: widget.hint,
        errorText: widget.error,
        suffixIcon: IconButton(
          onPressed: () {
            final onShown = widget.onShown;
            onShown == null ? setState(() => _isShown = !isShown) : onShown(!isShown);
          },
          icon: Icon(isShown ? Icons.visibility_off_outlined : Icons.visibility_outlined),
          tooltip: isShown ? t('common.hide') : t('common.show'),
        ),
      ),
      onChanged: (_) => widget.onChanged?.call(),
      onSubmitted: (_) => widget.onSubmitted?.call(),
    );
    return NoCopy(child: field);
  }
}

/// The menu of a field with a secret: what is in it goes neither to the clipboard nor to another app, where nothing
/// would clear it. See `copySecret`.
Widget pasteMenu(BuildContext context, EditableTextState field) => AdaptiveTextSelectionToolbar.buttonItems(
  anchors: field.contextMenuAnchors,
  buttonItems: [
    for (final item in field.contextMenuButtonItems)
      if (const [ContextMenuButtonType.paste, ContextMenuButtonType.selectAll].contains(item.type)) item,
  ],
);

/// The same for the keys of a keyboard.
class NoCopy extends StatelessWidget {
  const NoCopy({super.key, required this.child});

  final Widget child;

  @override
  Widget build(BuildContext context) => Actions(actions: {CopySelectionTextIntent: DoNothingAction()}, child: child);
}

/// What went wrong. A screen reader says it when it appears.
class ProblemText extends StatelessWidget {
  const ProblemText(Object this.problem, {super.key, this.title}) : text = null;
  const ProblemText.text(String this.text, {super.key, this.title}) : problem = null;

  final Object? problem;

  /// What to say, if the problem alone does not say it
  final String? text;

  /// What did not work. A whole sentence, without a dot.
  final String? title;

  @override
  Widget build(BuildContext context) {
    final colour = Theme.of(context).colorScheme.error;
    return Semantics(
      liveRegion: true,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          if (title case final title?)
            Text(
              title,
              style: TextStyle(color: colour, fontWeight: FontWeight.w600),
            ),
          Text(text ?? problemText(problem!), style: TextStyle(color: colour)),
        ],
      ),
    );
  }
}

/// A whole sentence.
String problemText(Object problem) => switch (problem) {
  Problem.wrongCredential => t('lock.wrong'),
  Problem.typingMistake || Problem.wrongCodeKind => t('errors.typingMistake'),
  Problem.damaged || Problem.unknownFormat || Problem.invalidContents => t('backup.damaged'),
  Problem.hasVault => t('native.hasVault'),
  Problem.removed => t('native.isRemoved'),
  Problem.needsNewerVersion => t('errors.newerVersion'),
  Problem.damagedDatabase => t('native.damagedDatabase'),
  Problem.newerDatabase => t('native.newerDatabase'),
  Problem.twoStates => t('native.twoStates'),
  Problem.full => t('common.noSpace'),
  Problem.passwordTooShort => t('start.tooShort'),
  Problem.maybeSaved => t('errors.notKnown'),
  Problem.notFound => t('errors.entryGone'),
  Problem.noDraft => t('errors.noDraft'),
  Problem.tooLarge => t('errors.tooLarge'),
  Problem.notOpen => t('errors.locked'),
  Problem.readOnly => t('errors.readOnly'),
  Problem.changed => t('errors.changed'),
  Problem.notConfirmed => t('errors.confirmAccess'),
  Problem.otherKit => t('keys.kitOutdated'),
  Problem.locked => t('locked.askAllAbout'),
  Problem.busy || Problem.tooSoon => t('native.busy'),
  Problem.offline => t('sync.noAnswer'),
  Problem.slow => t('sync.maybeSlow'),
  Problem.refused => t('sync.refusedServer'),
  Problem.gone => t('sync.nothingThere'),
  Problem.conflict => t('sync.tryInMoment'),
  Problem.notStorage => t('sync.notStorage'),
  Problem.clock => t('sync.clock'),
  Problem.region => t('sync.region'),
  Problem.account => t('sync.account'),
  Problem.signIn => t('sync.signInText'),
  Problem.code => t('sync.code'),
  Problem.taken => t('sync.taken'),
  Problem.notSynced => t('errors.other'),
  Problem.stopped => t('sync.paused'),
  Problem.unread => t('syncSetup.unreadTitle'),
  _ => t('errors.other'),
};

/// A long thing that cannot be stopped goes on.
class BusyButton extends StatelessWidget {
  const BusyButton({super.key, required this.text, required this.isBusy, required this.onPressed, this.isMain = true});

  final String text;
  final bool isBusy;
  final VoidCallback? onPressed;
  final bool isMain;

  @override
  Widget build(BuildContext context) {
    final onPressed = isBusy ? null : this.onPressed;
    final child = isBusy
        ? Row(
            mainAxisSize: MainAxisSize.min,
            spacing: 12,
            children: [
              const SizedBox.square(dimension: 18, child: CircularProgressIndicator(strokeWidth: 2)),
              Flexible(child: Text(text)),
            ],
          )
        : Text(text);
    return isMain
        ? FilledButton(onPressed: onPressed, child: child)
        : OutlinedButton(onPressed: onPressed, child: child);
  }
}

/// A choice from a few, with what it is for.
class Choose<T> extends StatelessWidget {
  const Choose({
    super.key,
    required this.label,
    this.hint,
    required this.value,
    required this.all,
    required this.onChanged,
  });

  final String label;
  final String? hint;
  final T value;
  final Map<T, String> all;
  final ValueChanged<T>? onChanged;

  @override
  Widget build(BuildContext context) => DropdownMenuFormField<T>(
    label: Text(label),
    helperText: hint,
    enabled: onChanged != null,
    expandedInsets: EdgeInsets.zero,
    initialSelection: value,
    dropdownMenuEntries: [
      for (final MapEntry(:key, :value) in all.entries) DropdownMenuEntry(value: key, label: value),
    ],
    onSelected: (chosen) {
      if (chosen is T && chosen != value) onChanged?.call(chosen);
    },
  );
}

/// A part of a page with a title of its own
class Section extends StatelessWidget {
  const Section(this.title, {super.key});

  final String title;

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.only(top: 12),
    child: Semantics(header: true, child: Text(title, style: Theme.of(context).textTheme.titleMedium)),
  );
}

/// Runs what a button does, and keeps what went wrong for [problem]. One at a time.
mixin Try<T extends StatefulWidget> on State<T> {
  bool isBusy = false;
  Object? problem;

  Future<void> attempt(Future<void> Function() work) async {
    if (isBusy) return;
    setState(() {
      isBusy = true;
      problem = null;
    });
    try {
      await work();
    } catch (error) {
      if (mounted) setState(() => problem = error);
    }
    if (mounted) setState(() => isBusy = false);
  }
}
