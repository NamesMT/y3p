import 'dart:async';
import 'dart:math';

import 'package:material_ui/material_ui.dart';

import 'backup.dart';
import 'entry.dart';
import 'follow.dart';
import 'form.dart';
import 'parts.dart';
import 'rust/dart.dart';
import 'seconds.dart';
import 'system.dart';

/// The list of an open vault, with the codes of now.
class Entries extends StatefulWidget {
  const Entries({super.key, required this.vault});

  final String vault;

  @override
  State<Entries> createState() => _EntriesState();
}

class _EntriesState extends State<Entries> with Follow {
  final _search = TextEditingController();
  List<Entry> _all = const [];
  List<Entry> _shown = const [];
  Safety? _safety;
  List<Draft> _drafts = const [];

  /// What went wrong in Rust without stopping anything
  Notes? _notes;

  @override
  void initState() {
    super.initState();
    _search.addListener(_filter);
  }

  @override
  Future<void> read() async {
    final List<Entry> all;
    try {
      all = await entries(vault: widget.vault);
      _safety = await safety(vault: widget.vault);
      _drafts = await drafts(vault: widget.vault);
      final notes = await takeNotes();
      final before = _notes;
      // Each comes once, and stays until the user has read it.
      _notes = Notes(
        secondCopyFailed: notes.secondCopyFailed,
        secondCopyDamaged: notes.secondCopyDamaged || (before?.secondCopyDamaged ?? false),
        deletedCopies: notes.deletedCopies + (before?.deletedCopies ?? 0),
        oldAccessLeft: notes.oldAccessLeft || (before?.oldAccessLeft ?? false),
      );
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

  Future<void> _open(Widget page) async {
    await Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => page));
    // Drafts are saved and dropped without a change of the vault.
    await refresh();
  }

  Future<void> _add() async {
    final kind = await showModalBottomSheet<Kind>(
      context: context,
      builder: (context) => SafeArea(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            for (final (kind, icon, title, about) in const [
              (Kind.password, Icons.password, 'Password', 'A login that y3p can fill in'),
              (Kind.code, Icons.timer_outlined, 'Code', 'The second step of a login, from a setup key'),
              (Kind.token, Icons.key_outlined, 'Token', 'An API key or another secret'),
            ])
              ListTile(
                leading: Icon(icon),
                title: Text(title),
                subtitle: Text(about),
                onTap: () => Navigator.of(context).pop(kind),
              ),
          ],
        ),
      ),
    );
    if (kind != null && mounted) await _open(EntryForm(vault: widget.vault, start: FormStart.create(kind)));
  }

  Future<void> _discard(Draft draft) async {
    final isSure = await ask(
      context,
      title: 'Discard these changes?',
      text: 'If you already set a new password on the website, it may be only here. You can’t undo this.',
      yes: 'Discard',
      no: 'Keep them',
    );
    if (!isSure) return;
    try {
      await dropDraft(vault: widget.vault, draft: draft.id);
    } catch (_) {
      // It is gone, or the vault was locked.
    }
    await refresh();
  }

  List<Widget> _notices() {
    final notes = _notes;
    return [
      if (notes != null && notes.secondCopyFailed)
        const Warning(
          title: 'The second copy of your vault is not up to date',
          text: 'Your changes are saved. But y3p could not write its second copy, perhaps because space is short.',
        ),
      if (notes != null && (notes.secondCopyDamaged || notes.deletedCopies > 0 || notes.oldAccessLeft))
        Warning(
          title: 'Something on this device was damaged',
          text: [
            if (notes.secondCopyDamaged) 'The second copy of your vaults was damaged. y3p made a new one.',
            if (notes.deletedCopies > 0) 'Some earlier copies could not be read and are gone.',
            if (notes.oldAccessLeft) 'An old file on this device still opens with your old password or kit.',
          ].join(' '),
          button: 'OK',
          onPressed: () => setState(() => _notes = null),
        ),
      for (final draft in _drafts) _draftNotice(draft),
      if (_safety case final safety? when _all.isNotEmpty || !safety.hasKit)
        if (dangerOf(safety) case final danger?)
          Warning(
            title: danger,
            button: 'Backup and recovery',
            onPressed: () => _open(BackupPage(vault: widget.vault)),
          ),
    ];
  }

  Widget _draftNotice(Draft draft) {
    final start = FormStart.ofDraft(draft);
    final name = start?.now?.name ?? '';
    return Warning(
      title: 'Your changes are not saved yet',
      text: start == null ? 'This draft can’t be read.' : (name.isEmpty ? 'An entry without a name' : name),
      button: start == null ? 'Discard' : 'Go on',
      onPressed: () => start == null ? _discard(draft) : _open(EntryForm(vault: widget.vault, start: start)),
    );
  }

  @override
  void dispose() {
    _search.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => Scaffold(
    floatingActionButton: FloatingActionButton(onPressed: _add, tooltip: 'Add an entry', child: const Icon(Icons.add)),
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
                PopupMenuButton<Widget>(
                  tooltip: 'More',
                  onSelected: _open,
                  itemBuilder: (_) => [
                    PopupMenuItem(
                      value: BackupPage(vault: widget.vault),
                      child: const Text('Backup and recovery'),
                    ),
                    PopupMenuItem(
                      value: TrashPage(vault: widget.vault),
                      child: const Text('Trash'),
                    ),
                  ],
                ),
              ],
            ),
          ),
          Expanded(
            child: CustomScrollView(
              slivers: [
                SliverPadding(
                  padding: const EdgeInsets.symmetric(horizontal: 16),
                  sliver: SliverList.list(
                    children: [
                      for (final notice in _notices())
                        Padding(padding: const EdgeInsets.only(bottom: 8), child: notice),
                    ],
                  ),
                ),
                if (_shown.isEmpty)
                  SliverFillRemaining(
                    hasScrollBody: false,
                    child: Center(child: Text(_all.isEmpty ? 'This vault is empty.' : 'Nothing found.')),
                  )
                else
                  SliverPadding(
                    // The last row is not below the button.
                    padding: EdgeInsets.fromLTRB(16, 4, 16, 88 + MediaQuery.paddingOf(context).bottom),
                    sliver: SliverList.builder(
                      itemCount: _shown.length,
                      itemBuilder: (_, index) {
                        final entry = _shown[index];
                        return _Row(
                          key: ValueKey(entry.id),
                          vault: widget.vault,
                          entry: entry,
                          onOpen: () => _open(EntryPage(vault: widget.vault, entry: entry.id)),
                        );
                      },
                    ),
                  ),
              ],
            ),
          ),
        ],
      ),
    ),
  );
}

class _Row extends StatelessWidget {
  const _Row({super.key, required this.vault, required this.entry, required this.onOpen});

  final String vault;
  final Entry entry;
  final VoidCallback onOpen;

  @override
  Widget build(BuildContext context) {
    final colours = Theme.of(context).colorScheme;
    final account = entry.account;
    final what = entry.isLocked
        ? null
        : switch (entry.kind) {
            Kind.code => Secret.code,
            Kind.password when entry.hasPassword => Secret.password,
            Kind.token => Secret.token,
            _ => null,
          };
    return Card(
      elevation: 0,
      margin: const EdgeInsets.only(bottom: 8),
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(14),
        side: BorderSide(color: colours.outlineVariant),
      ),
      clipBehavior: Clip.antiAlias,
      child: InkWell(
        onTap: onOpen,
        child: Padding(
          padding: const EdgeInsets.fromLTRB(16, 12, 4, 12),
          child: Row(
            children: [
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(entry.name.isEmpty ? 'No name' : entry.name, style: Theme.of(context).textTheme.titleMedium),
                    if (account != null && account.isNotEmpty)
                      Text(account, style: TextStyle(color: colours.onSurfaceVariant)),
                    if (entry.hasCode && !entry.isLocked) RunningCode(vault: vault, entry: entry.id),
                  ],
                ),
              ),
              if (what != null)
                IconButton(
                  onPressed: () => copyAndSay(context, vault, entry, what),
                  icon: const Icon(Icons.copy_outlined),
                  tooltip: 'Copy ${what.name} for ${entry.name}',
                ),
            ],
          ),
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
  bool _isReading = false;

  @override
  void initState() {
    super.initState();
    seconds.addListener(_look);
    unawaited(_read());
  }

  void _look() {
    final code = _code;
    // More than a whole period is left if somebody put the clock back.
    if (code == null || code.left <= 0 || code.left > 1) unawaited(_read());
  }

  Future<void> _read() async {
    if (_isReading) return;
    _isReading = true;
    try {
      final now = await code(vault: widget.vault, entry: widget.entry);
      if (mounted) setState(() => _code = now);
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
    final code = _code;
    if (code == null) return const SizedBox(height: 36);
    final digits = code.digits;
    final half = digits.length ~/ 2;
    final colours = Theme.of(context).colorScheme;
    // With large text, the ring goes below.
    return Wrap(
      spacing: 12,
      crossAxisAlignment: WrapCrossAlignment.center,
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
              painter: _Ring(code, colours.primary, colours.outlineVariant),
            ),
          ),
        ),
      ],
    );
  }
}

extension on Code {
  /// The part of the period that is left.
  double get left => (endMs - DateTime.now().millisecondsSinceEpoch) / 1000 / period;
}

class _Ring extends CustomPainter {
  _Ring(this.code, this.colour, this.behind) : super(repaint: seconds);

  final Code code;
  final Color colour;
  final Color behind;

  @override
  void paint(Canvas canvas, Size size) {
    final area = (Offset.zero & size).deflate(1.5);
    final paint = Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = 3;
    canvas
      ..drawArc(area, 0, 2 * pi, false, paint..color = behind)
      ..drawArc(area, -pi / 2, 2 * pi * code.left.clamp(0, 1), false, paint..color = colour);
  }

  @override
  bool shouldRepaint(_Ring old) => old.code != code || old.colour != colour || old.behind != behind;
}
