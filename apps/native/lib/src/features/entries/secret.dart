import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../app/shell.dart';
import '../../ui/parts.dart';
import '../../ui/texts.dart';

/// Hides a secret after the time that the user chose, and when the app goes out of sight.
mixin Hiding<T extends StatefulWidget> on State<T> {
  Timer? _hides;
  late final AppLifecycleListener _sight;

  void hide();

  /// From now on
  void hideLater() {
    _hides?.cancel();
    _hides = Timer(Duration(seconds: Shell.of(context).settings.hideAfter), hide);
  }

  @override
  void initState() {
    super.initState();
    _sight = AppLifecycleListener(onHide: hide);
  }

  @override
  void dispose() {
    _hides?.cancel();
    _sight.dispose();
    super.dispose();
  }
}

/// A secret that comes here only once the user wants to see it, and not for long.
class SecretView<T> extends StatefulWidget {
  const SecretView({
    super.key,
    this.label,
    required this.showLabel,
    required this.hideLabel,
    required this.read,
    required this.builder,
    this.version,
    this.copy,
  });

  /// Above it
  final String? label;

  /// For a screen reader
  final String showLabel;
  final String hideLabel;
  final Future<T> Function() read;
  final Widget Function(BuildContext context, T secret) builder;

  /// Another one: then what is shown is read again.
  final Object? version;

  /// The button that copies it. It gets what is shown.
  final Widget? Function(T? shown)? copy;

  @override
  State<SecretView<T>> createState() => _SecretViewState<T>();
}

class _SecretViewState<T> extends State<SecretView<T>> with Hiding {
  /// A list of its own, because nothing could be a secret too.
  List<T> _shown = const [];
  Object? _problem;
  int _turn = 0;

  @override
  void hide() {
    _turn++;
    if (mounted) setState(() => _shown = const []);
  }

  Future<void> _read() async {
    final turn = ++_turn;
    try {
      final secret = await widget.read();
      if (!mounted || turn != _turn) return;
      setState(() {
        _shown = [secret];
        _problem = null;
      });
    } catch (problem) {
      if (mounted && turn == _turn) {
        setState(() {
          _shown = const [];
          _problem = problem;
        });
      }
    }
  }

  Future<void> _show() async {
    await _read();
    if (mounted) hideLater();
  }

  @override
  void didUpdateWidget(SecretView<T> old) {
    super.didUpdateWidget(old);
    if (_shown.isNotEmpty && old.version != widget.version) unawaited(_read());
  }

  @override
  Widget build(BuildContext context) {
    final isShown = _shown.isNotEmpty;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        if (widget.label case final label?)
          Text(label, style: TextStyle(color: Theme.of(context).colorScheme.onSurfaceVariant)),
        if (isShown)
          widget.builder(context, _shown.single)
        else
          const ExcludeSemantics(child: Text('••••••••', style: TextStyle(fontSize: 16))),
        if (_problem case final problem?) ProblemText(problem),
        Wrap(
          spacing: 8,
          children: [
            ?widget.copy?.call(_shown.firstOrNull),
            TextButton(
              onPressed: isShown ? hide : _show,
              child: Text(
                isShown ? t('common.hide') : t('common.show'),
                semanticsLabel: isShown ? widget.hideLabel : widget.showLabel,
              ),
            ),
          ],
        ),
      ],
    );
  }
}

/// A secret as text. It can be long.
class SecretText extends StatelessWidget {
  const SecretText(this.text, {super.key});

  final String text;

  @override
  Widget build(BuildContext context) => Text(text, style: const TextStyle(fontSize: 18, fontWeight: FontWeight.w600));
}
