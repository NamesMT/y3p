import 'dart:async';
import 'dart:math';

import 'package:material_ui/material_ui.dart';

import 'rust/dart.dart';
import 'seconds.dart';

/// The list of an open vault, with the codes of now.
class Entries extends StatefulWidget {
  const Entries({super.key, required this.vault});

  final String vault;

  @override
  State<Entries> createState() => _EntriesState();
}

class _EntriesState extends State<Entries> {
  final _search = TextEditingController();
  List<Entry> _all = const [];
  List<Entry> _shown = const [];
  StreamSubscription<void>? _changes;

  @override
  void initState() {
    super.initState();
    _search.addListener(_filter);
    unawaited(_follow());
  }

  Future<void> _follow() async {
    _changes = (await watch()).listen((_) => _read());
    await _read();
  }

  Future<void> _read() async {
    final List<Entry> all;
    try {
      all = await entries(vault: widget.vault);
    } catch (_) {
      // It was locked meanwhile: the lock screen is on its way.
      return;
    }
    if (!mounted) return;
    final names = {for (final entry in all) entry.id: entry.name.toLowerCase()};
    _all = [
      for (final entry in all)
        if (!entry.inTrash) entry,
    ]..sort((one, other) => names[one.id]!.compareTo(names[other.id]!));
    _filter();
  }

  void _filter() {
    final wanted = _search.text.trim().toLowerCase();
    bool fits(Entry entry) =>
        entry.name.toLowerCase().contains(wanted) || (entry.account?.toLowerCase().contains(wanted) ?? false);
    setState(() => _shown = wanted.isEmpty ? _all : _all.where(fits).toList());
  }

  @override
  void dispose() {
    unawaited(_changes?.cancel());
    _search.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => Scaffold(
    body: SafeArea(
      bottom: false,
      child: Column(
        children: [
          Padding(
            padding: const EdgeInsets.fromLTRB(16, 12, 8, 8),
            child: Row(
              children: [
                Expanded(
                  child: TextField(
                    controller: _search,
                    enableIMEPersonalizedLearning: false,
                    decoration: const InputDecoration(hintText: 'Search', prefixIcon: Icon(Icons.search)),
                  ),
                ),
                const IconButton(onPressed: lock, icon: Icon(Icons.lock_outline), tooltip: 'Lock'),
              ],
            ),
          ),
          Expanded(
            child: _shown.isEmpty
                ? Center(child: Text(_all.isEmpty ? 'This vault is empty.' : 'Nothing found.'))
                : ListView.builder(
                    padding: EdgeInsets.fromLTRB(16, 4, 16, 16 + MediaQuery.paddingOf(context).bottom),
                    itemCount: _shown.length,
                    itemBuilder: (_, index) {
                      final entry = _shown[index];
                      return _Row(key: ValueKey(entry.id), vault: widget.vault, entry: entry);
                    },
                  ),
          ),
        ],
      ),
    ),
  );
}

class _Row extends StatelessWidget {
  const _Row({super.key, required this.vault, required this.entry});

  final String vault;
  final Entry entry;

  @override
  Widget build(BuildContext context) {
    final colours = Theme.of(context).colorScheme;
    final account = entry.account;
    return Card(
      elevation: 0,
      margin: const EdgeInsets.only(bottom: 8),
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(14),
        side: BorderSide(color: colours.outlineVariant),
      ),
      child: Padding(
        padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 12),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(entry.name, style: Theme.of(context).textTheme.titleMedium),
            if (account != null && account.isNotEmpty) Text(account, style: TextStyle(color: colours.onSurfaceVariant)),
            if (entry.hasCode && !entry.isLocked) RunningCode(vault: vault, entry: entry.id),
          ],
        ),
      ),
    );
  }
}

/// The code of now. Only a row that is on the screen has one, and it asks Rust once in each period.
class RunningCode extends StatefulWidget {
  const RunningCode({super.key, required this.vault, required this.entry});

  final String vault;
  final String entry;

  @override
  State<RunningCode> createState() => _RunningCodeState();
}

class _RunningCodeState extends State<RunningCode> {
  Code? _code;
  DateTime _end = DateTime.fromMillisecondsSinceEpoch(0);
  bool _isReading = false;

  @override
  void initState() {
    super.initState();
    seconds.addListener(_look);
    unawaited(_read());
  }

  void _look() {
    if (!_end.isAfter(DateTime.now())) unawaited(_read());
  }

  Future<void> _read() async {
    if (_isReading) return;
    _isReading = true;
    try {
      final now = await code(vault: widget.vault, entry: widget.entry);
      if (!mounted) return;
      // Codes change with the seconds of the clock.
      final second = DateTime.now().millisecondsSinceEpoch ~/ 1000;
      setState(() {
        _code = now;
        _end = DateTime.fromMillisecondsSinceEpoch((second + now.validSeconds) * 1000);
      });
    } catch (_) {
      // It was locked meanwhile, or it is gone.
    } finally {
      _isReading = false;
    }
  }

  @override
  void dispose() {
    seconds.removeListener(_look);
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final digits = _code?.digits ?? '';
    final half = digits.length ~/ 2;
    final colours = Theme.of(context).colorScheme;
    return Row(
      spacing: 12,
      children: [
        Text(
          '${digits.substring(0, half)} ${digits.substring(half)}',
          semanticsLabel: digits.split('').join(' '),
          style: const TextStyle(
            fontSize: 26,
            fontWeight: FontWeight.w600,
            fontFeatures: [FontFeature.tabularFigures()],
          ),
        ),
        ExcludeSemantics(
          child: RepaintBoundary(
            child: CustomPaint(
              size: const Size.square(18),
              painter: _Ring(_end, _code?.period ?? 30, colours.primary, colours.outlineVariant),
            ),
          ),
        ),
      ],
    );
  }
}

class _Ring extends CustomPainter {
  _Ring(this.end, this.period, this.colour, this.behind) : super(repaint: seconds);

  final DateTime end;
  final int period;
  final Color colour;
  final Color behind;

  @override
  void paint(Canvas canvas, Size size) {
    final left = end.difference(DateTime.now()).inMilliseconds / 1000 / period;
    final area = (Offset.zero & size).deflate(1.5);
    final paint = Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = 3;
    canvas
      ..drawArc(area, 0, 2 * pi, false, paint..color = behind)
      ..drawArc(area, -pi / 2, 2 * pi * left.clamp(0, 1), false, paint..color = colour);
  }

  @override
  bool shouldRepaint(_Ring old) => old.end != end || old.colour != colour || old.behind != behind;
}
