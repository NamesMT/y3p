import 'dart:async';
import 'dart:math';

import 'package:material_ui/material_ui.dart';

import '../../app/follow.dart';
import '../../app/shell.dart';
import '../../platform/clipboard.dart';
import '../../rust/dart.dart';
import '../../rust/dart/entries.dart' hide EntryForm;
import '../../rust/dart/fresh.dart';
import '../../rust/dart/safety.dart';
import '../../rust/dart/sync.dart';
import '../../ui/look.dart';
import '../../ui/parts.dart';
import '../../ui/seconds.dart';
import '../../ui/texts.dart';
import '../../ui/tile.dart';
import '../backup/backup.dart';
import '../backup/fresh.dart';
import '../settings/settings.dart';
import '../sync/sync.dart';
import '../sync/sync_texts.dart';
import '../transfer/import.dart';
import '../transfer/plain.dart';
import 'entry.dart';
import 'form.dart';

/// In the order of the tabs
const kinds = [Kind.code, Kind.password, Kind.token];

IconData iconOf(Kind kind) => switch (kind) {
  Kind.code => Icons.timer_outlined,
  Kind.password => Icons.password,
  Kind.token => Icons.key_outlined,
  Kind.unknown => Icons.help_outline,
};

/// The list of an open vault, with the codes of now.
class Entries extends StatefulWidget {
  const Entries({super.key, required this.vault, required this.backup, required this.readOnly});
  final Reading? backup;
  final bool readOnly;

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
  SyncView? _sync;
  FreshGuideView? _fresh;
  Kind _kind = Kind.code;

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
      if (widget.backup == null) {
        _notes = await notes();
        _sync = await syncView(vault: widget.vault);
        if (!widget.readOnly) {
          _safety = await safety(vault: widget.vault);
          _drafts = await drafts(vault: widget.vault);
          _fresh = await freshGuide(vault: widget.vault);
        }
      }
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
        entry.name.toLowerCase().contains(wanted) ||
        (entry.account?.toLowerCase().contains(wanted) ?? false) ||
        (entry.sitePasskey?.rpId.toLowerCase().contains(wanted) ?? false) ||
        (entry.sitePasskey?.userName.toLowerCase().contains(wanted) ?? false) ||
        entry.websites.any((website) => website.address.toLowerCase().contains(wanted));
    // A search looks everywhere. What is not of the kind on the screen comes after the rest.
    final found = wanted.isEmpty ? _all.where(_isHere) : _all.where(fits);
    setState(() => _shown = [...found.where(_isHere), ...found.where((entry) => !_isHere(entry))]);
  }

  bool _isHere(Entry entry) => entry.kind == _kind || (entry.kind == Kind.unknown && _kind == Kind.code);

  void _choose(int index) {
    _kind = kinds[index];
    _filter();
  }

  Future<void> _open(Widget page) async {
    await Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => page));
    // Drafts are saved and dropped without a change of the vault.
    await refresh();
  }

  Future<void> _add() => _open(EntryForm.add(vault: widget.vault, kind: _kind));

  Future<void> _discard(Draft draft) async {
    final isSure = await ask(
      context,
      title: t('form.discardTitle'),
      text: sentences([t('form.discardPassword'), t('form.noUndo')]),
      yes: t('form.discard'),
      no: t('common.keepThem'),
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
      if (widget.backup case final backup?)
        Warning(
          title: t('backup.readOnlyTitle', {'vault': isolated(backup.name)}),
          text: t('backup.readOnlyAbout'),
          button: t('backup.closeIt'),
          onPressed: closeReading,
        )
      else if (widget.readOnly)
        Warning(title: t('errors.readOnly'), text: t('errors.newerVersion')),
      if (notes != null && notes.secondCopyFailed)
        Warning(title: t('native.copyFailed'), text: t('native.copyFailedAbout')),
      if (notes != null && (notes.secondCopyDamaged || notes.deletedCopies > 0 || notes.oldAccessLeft))
        Warning(
          title: t('native.damageHere'),
          text: sentences([
            if (notes.secondCopyDamaged) t('native.copyDamaged'),
            if (notes.deletedCopies > 0) t('keys.copiesDeleted', {'number': notes.deletedCopies}),
            if (notes.oldAccessLeft) t('native.oldAccess'),
          ]),
          button: t('common.gotIt'),
          onPressed: notesRead,
        ),
      for (final draft in _drafts) _draftNotice(draft),
      if (_fresh != null)
        Warning(
          title: t('fresh.notice', {
            'vault': isolated(
              Shell.of(context).vault(widget.vault) == null ? '' : nameOf(Shell.of(context).vault(widget.vault)!),
            ),
          }),
          text: t('fresh.noticeAbout'),
          button: t('common.continue'),
          onPressed: () => _open(FreshGuidePage(vault: widget.vault)),
        ),
      if (_sync case final sync?)
        if (syncLineText(sync, _safety, DateTime.now().millisecondsSinceEpoch) case final line
            when line.asks || sync.isNew)
          Warning(
            title: line.text,
            button: t('settings.sync'),
            onPressed: () => _open(SyncPage(vault: widget.vault, readOnly: widget.readOnly)),
          ),
      if (_safety case final safety? when _all.isNotEmpty || !safety.hasKit || safety.waitsFor != null)
        if (dangerOf(safety) case final danger?)
          Warning(
            title: danger,
            button: t('backup.title'),
            onPressed: () => _open(BackupPage(vault: widget.vault)),
          ),
    ];
  }

  Widget _draftNotice(Draft draft) {
    final kind = draft.kind?.name;
    final name = draft.name.trim();
    final title = kind == null
        ? t('form.draftDamaged')
        : draft.isNew
        ? (name.isEmpty ? t('form.draftNew', {'kind': kind}) : t('form.draftNewOf', {'kind': kind, 'name': name}))
        : (name.isEmpty
              ? t('form.draftEdited', {'kind': kind})
              : t('form.draftEditedOf', {'kind': kind, 'name': name}));
    return Warning(
      title: t('form.draftsTitle'),
      text: title,
      button: kind == null ? t('form.discard') : t('common.goOn'),
      onPressed: () => kind == null ? _discard(draft) : _open(EntryForm.draft(vault: widget.vault, draft: draft.id)),
    );
  }

  @override
  void dispose() {
    _search.dispose();
    super.dispose();
  }

  Widget _menu(BuildContext context) {
    final shell = Shell.of(context);
    PopupMenuItem<VoidCallback> item(String title, VoidCallback run) => PopupMenuItem(value: run, child: Text(title));
    final vault = widget.vault;
    return PopupMenuButton<VoidCallback>(
      tooltip: t('native.more'),
      onSelected: (run) => run(),
      itemBuilder: (_) => [
        if (shell.vaults.length > 1) ...[
          for (final other in shell.vaults)
            CheckedPopupMenuItem(
              value: () => shell.choose(other.id),
              checked: other.id == vault,
              child: Text(other.isOpen ? nameOf(other) : t('vault.locked', {'name': nameOf(other)})),
            ),
          const PopupMenuDivider(),
        ],
        if (!widget.readOnly) item(t('page.import'), () => _open(ImportPage(vault: vault))),
        if (!widget.readOnly) item(t('plainExport.title'), () => _open(PlainPage(vault: vault))),
        if (!widget.readOnly) item(t('backup.title'), () => _open(BackupPage(vault: vault))),
        item(t('settings.sync'), () => _open(SyncPage(vault: vault, readOnly: widget.readOnly))),
        if (!widget.readOnly) item(t('trash.title'), () => _open(TrashPage(vault: vault))),
        item(t('settings.title'), () => _open(SettingsPage(vault: vault))),
      ],
    );
  }

  @override
  Widget build(BuildContext context) => Scaffold(
    floatingActionButton: widget.readOnly
        ? null
        : FloatingActionButton(
            onPressed: _add,
            tooltip: t('entry.add', {'kind': _kind.name}),
            child: const Icon(Icons.add),
          ),
    bottomNavigationBar: NavigationBar(
      selectedIndex: kinds.indexOf(_kind),
      onDestinationSelected: _choose,
      destinations: [
        for (final kind in kinds)
          NavigationDestination(icon: Icon(iconOf(kind)), label: t('entry.titles', {'kind': kind.name})),
      ],
    ),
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
                    textInputAction: TextInputAction.search,
                    decoration: InputDecoration(
                      hintText: t('entry.search', {'kind': _kind.name}),
                      prefixIcon: const Icon(Icons.search),
                      suffixIcon: _search.text.isEmpty
                          ? null
                          : IconButton(
                              onPressed: _search.clear,
                              icon: const Icon(Icons.close),
                              tooltip: t('entry.clearSearch'),
                            ),
                    ),
                  ),
                ),
                IconButton(onPressed: lock, icon: const Icon(Icons.lock_outline), tooltip: t('native.lock')),
                if (widget.backup == null) _menu(context),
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
                    child: Padding(
                      padding: const EdgeInsets.all(32),
                      child: Center(
                        child: Text(
                          _search.text.trim().isEmpty ? t('native.none', {'kind': _kind.name}) : t('native.noMatch'),
                          textAlign: TextAlign.center,
                        ),
                      ),
                    ),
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
                          onOpen: () =>
                              _open(EntryPage(vault: widget.vault, entry: entry.id, readOnly: widget.readOnly)),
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
    final shapes = Shapes.of(context);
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
        borderRadius: BorderRadius.circular(shapes.corner),
        side: BorderSide(color: colours.outlineVariant),
      ),
      clipBehavior: Clip.antiAlias,
      child: InkWell(
        onTap: onOpen,
        child: Padding(
          padding: EdgeInsets.fromLTRB(16, shapes.row, 4, shapes.row),
          child: Row(
            children: [
              EntryTile(name: entry.name, icon: entry.icon, hue: entry.hue),
              const SizedBox(width: 12),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(
                      entry.name.isEmpty ? t('entry.noName') : entry.name,
                      style: Theme.of(context).textTheme.titleMedium,
                    ),
                    if (account != null && account.isNotEmpty)
                      Text(account, style: TextStyle(color: colours.onSurfaceVariant)),
                    if (entry.expiresOn case final day?) Text(expiry(day)),
                    if (entry.sitePasskey != null) Text(t('sitePasskeys.inEntry')),
                    if (entry.hasConflicts) Text(t('versions.conflict')),
                    if (entry.isLocked) Text(t('locked.name')),
                    if (entry.hasCode && !entry.isLocked && Shell.of(context).settings.showsCodes)
                      RunningCode(key: ValueKey(entry.changedMs), vault: vault, entry: entry.id),
                  ],
                ),
              ),
              if (what != null)
                IconButton(
                  onPressed: () => copyAndSay(context, vault, entry, what),
                  icon: const Icon(Icons.copy_outlined),
                  tooltip: t('entry.copyFor', {'kind': what.name, 'name': entry.name}),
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
    final size = Shapes.of(context).code;
    if (code == null) return SizedBox(height: size * 1.4);
    final digits = code.digits;
    final half = digits.length ~/ 2;
    final colours = Theme.of(context).colorScheme;
    // With large text, the ring goes below.
    return Wrap(
      spacing: 12,
      crossAxisAlignment: WrapCrossAlignment.center,
      children: [
        ListenableBuilder(
          listenable: seconds,
          builder: (_, _) {
            final leftSeconds = ((code.endMs - DateTime.now().millisecondsSinceEpoch) / 1000).ceil().clamp(
              0,
              code.period,
            );
            return Text(
              '${digits.substring(0, half)} ${digits.substring(half)}',
              semanticsLabel: '${digits.split('').join(' ')}, ${t('entry.secondsLeft', {'seconds': leftSeconds})}',
              style: TextStyle(
                fontSize: size,
                fontWeight: FontWeight.w600,
                fontFeatures: const [FontFeature.tabularFigures()],
              ),
            );
          },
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

String expiry(int day) {
  final now = DateTime.now();
  final today = DateTime.utc(now.year, now.month, now.day);
  return dateOfDay(day).isBefore(today)
      ? t('entry.expired', {'date': dayText(day)})
      : t('entry.expires', {'date': dayText(day)});
}
