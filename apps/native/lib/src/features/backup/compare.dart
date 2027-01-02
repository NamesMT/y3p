import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../app/follow.dart';
import '../../app/shell.dart';
import '../../platform/files.dart';
import '../../rust/dart/safety.dart';
import '../../rust/problem.dart';
import '../../ui/parts.dart';
import '../../ui/texts.dart';

class Copies extends StatefulWidget {
  const Copies({super.key, required this.vault});
  final String vault;

  @override
  State<Copies> createState() => _CopiesState();
}

class _CopiesState extends State<Copies> with Follow, Try {
  List<EarlierCopy>? _copies;

  @override
  Future<void> read() async {
    try {
      final all = await earlierCopies(vault: widget.vault);
      if (mounted) setState(() => _copies = all);
    } catch (error) {
      if (mounted) setState(() => problem = error);
    }
  }

  Future<void> _compare([EarlierCopy? copy]) => attempt(() async {
    final file = copy == null ? await openFile() : null;
    if (!mounted || (file == null && copy == null)) return;
    await Navigator.push(
      context,
      MaterialPageRoute<void>(
        builder: (_) => Compare(vault: widget.vault, copy: copy, file: file),
      ),
    );
  });

  Future<void> _delete(EarlierCopy copy) => attempt(() async {
    if (await ask(
      context,
      title: t('backup.earlierFrom', {'date': momentText(copy.savedMs, withSeconds: true)}),
      text: t('form.noUndo'),
      yes: t('vaults.delete'),
      no: t('common.cancel'),
    )) {
      await deleteCopy(vault: widget.vault, copy: copy.id);
    }
  });

  @override
  Widget build(BuildContext context) => FormPage(
    title: t('backup.copies'),
    onBack: isBusy ? null : () => Navigator.pop(context),
    children: [
      Text(t('compare.copiesAbout', {'vault': isolated(nameOf(Shell.of(context).vault(widget.vault)!))})),
      Hint(t('compare.noBackup')),
      OutlinedButton(onPressed: isBusy ? null : _compare, child: Text(t('backup.openTitle'))),
      if (problem case final error?) ProblemText(error),
      if (_copies?.isEmpty == true) Text(t('compare.noCopies')),
      for (final copy in _copies ?? <EarlierCopy>[])
        ListTile(
          title: Text(momentText(copy.savedMs, withSeconds: true)),
          subtitle: copy.before == null ? null : Text(t('compare.before', {'reason': copy.before!.name})),
          onTap: isBusy ? null : () => _compare(copy),
          leading: Icon(Icons.compare_arrows, semanticLabel: t('compare.compare')),
          trailing: IconButton(
            onPressed: isBusy ? null : () => _delete(copy),
            icon: const Icon(Icons.delete_outline),
            tooltip: t('vaults.delete'),
          ),
        ),
    ],
  );
}

class Compare extends StatefulWidget {
  const Compare({super.key, required this.vault, this.copy, this.file}) : assert((copy == null) != (file == null));
  final String vault;
  final EarlierCopy? copy;
  final List<int>? file;

  @override
  State<Compare> createState() => _CompareState();
}

class _CompareState extends State<Compare> with Try {
  final _password = TextEditingController();
  bool _asks = false;
  Comparison? _result;
  int? _unsealed;
  final _picked = <String, Set<int>>{};
  ((String, int), (String, String))? _shown;
  Timer? _hide;

  @override
  void initState() {
    super.initState();
    unawaited(_load());
  }

  Future<void> _load() => attempt(() async {
    _shown = null;
    _picked.clear();
    _result = null;
    final password = _asks ? _password.text : null;
    try {
      final result = widget.copy == null
          ? await compareBackup(vault: widget.vault, backup: widget.file!, password: password)
          : await compareCopy(vault: widget.vault, copy: widget.copy!.id, password: password);
      if (!mounted) return;
      _password.clear();
      _asks = false;
      _result = result;
    } on Problem catch (error) {
      if (error != Problem.locked) rethrow;
      _asks = true;
    }
  });

  @override
  void dispose() {
    _hide?.cancel();
    _password.dispose();
    unawaited(closeComparison());
    super.dispose();
  }

  Future<void> _save() => attempt(() async {
    final picks = [
      for (final item in _picked.entries)
        Pick(entry: item.key, fields: item.value.isEmpty ? null : item.value.toList()),
    ];
    _unsealed = await bringBack(picks: picks);
    _shown = null;
    await closeComparison();
  });

  Future<void> _show(Difference entry, int index) => attempt(() async {
    final key = (entry.entry, index);
    _hide?.cancel();
    final wasShown = _shown?.$1 == key;
    _shown = null;
    if (wasShown) return;
    final seconds = Shell.of(context).settings.hideAfter;
    Future<String> value(bool there) async {
      final found = await revealDifference(entry: entry.entry, field: index, there: there);
      final settings = found.settings;
      return [
        found.text.isEmpty ? t('compare.none') : isolated(found.text),
        if (settings != null) ...[
          settings.algorithm,
          t('field.digits', {'number': settings.digits}),
          t('field.seconds', {'number': settings.seconds}),
        ],
      ].join(' · ');
    }

    final here = entry.here == Place.live || entry.here == Place.inTrash;
    final values = (here ? await value(false) : t('compare.none'), await value(true));
    if (!mounted) return;
    _shown = (key, values);
    _hide = Timer(Duration(seconds: seconds), () => setState(() => _shown = null));
  });

  String _plain(PlainValue? value, FieldKind kind) {
    if (value == null) return t('compare.none');
    if (value.number case final number?) return kind == FieldKind.expiryDate ? dayText(number) : '$number°';
    return value.withSubdomains ? t('field.withSubdomains', {'website': isolated(value.text)}) : isolated(value.text);
  }

  String get _kind => widget.copy == null ? 'backup' : 'earlier';

  Widget _field(Difference entry, int index, DifferentField field, bool individual) {
    final kind = field.field;
    final secret = const {
      FieldKind.password,
      FieldKind.token,
      FieldKind.setupKey,
      FieldKind.notes,
      FieldKind.recoveryCodes,
    }.contains(kind);
    final shown = _shown?.$1 == (entry.entry, index) ? _shown?.$2 : null;
    final name = fieldName(kind);
    final label = field.number == null ? name : t('compare.numbered', {'name': name, 'number': field.number});
    final values = kind == FieldKind.usedRecoveryCodes
        ? (t('compare.asMarked'), t('compare.moreUsed'))
        : secret
        ? shown
        : (_plain(field.here, kind), _plain(field.there, kind));
    final picked = _picked[entry.entry];
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        if (individual && entry.canTake)
          CheckboxListTile(
            title: Text(label),
            value: picked?.contains(index) ?? false,
            onChanged: isBusy
                ? null
                : (yes) => setState(() {
                    if (yes!) {
                      (_picked[entry.entry] ??= {}).add(index);
                    } else {
                      picked!.remove(index);
                      if (picked.isEmpty) _picked.remove(entry.entry);
                    }
                  }),
          )
        else
          Section(label),
        if (field.inHistory) Hint(t('compare.alsoEarlier')),
        if (values != null) ...[
          Text('${t('backup.onThisDevice')} · ${values.$1}'),
          Text('${t('compare.copy', {'kind': _kind})} · ${values.$2}'),
        ],
        if (secret)
          TextButton(
            onPressed: isBusy ? null : () => _show(entry, index),
            child: Text(shown == null ? t('compare.showOne', {'name': label}) : t('compare.hideOne', {'name': label})),
          ),
      ],
    );
  }

  List<Widget> _entry(Difference entry, String vault) {
    final canTake = entry.canTake && !Shell.of(context).vault(widget.vault)!.isReadOnly;
    final individual = entry.here == Place.live || entry.here == Place.inTrash && entry.fields.isNotEmpty;
    final name = entry.name.isEmpty ? t('entry.noName') : isolated(entry.name);
    return [
      const Divider(),
      Section([name, if (entry.account case final account?) isolated(account)].join(' · ')),
      if (entry.isLocked) Hint(t('locked.askUnnamed')),
      if (entry.trashedMs case final date?) Text(t('compare.trashThere', {'date': momentText(date), 'vault': vault})),
      if (entry.hasConflict) Hint(t('compare.twoDevices')),
      if (!entry.canTake)
        Warning(
          title: t('compare.cantTake'),
          text: entry.isDamaged ? t('compare.unreadable') : t('compare.cantTakeAbout'),
        )
      else if (canTake && entry.here != Place.live) ...[
        if (individual)
          Text(t('compare.inTrash'))
        else
          CheckboxListTile(
            title: Text(switch (entry.here) {
              Place.erased => t('compare.erased'),
              Place.inTrash => t('compare.inTrash'),
              _ => t('compare.missing', {'vault': vault}),
            }),
            value: _picked.containsKey(entry.entry),
            onChanged: isBusy
                ? null
                : (yes) => setState(() {
                    if (yes!) {
                      _picked[entry.entry] = {};
                    } else {
                      _picked.remove(entry.entry);
                    }
                  }),
          ),
      ],
      for (final (index, field) in entry.fields.indexed) _field(entry, index, field, individual && canTake),
    ];
  }

  @override
  Widget build(BuildContext context) {
    final current = Shell.of(context).vault(widget.vault)!;
    final vault = isolated(nameOf(current));
    final count = _picked.values.fold(0, (total, fields) => total + (fields.isEmpty ? 1 : fields.length));
    return FormPage(
      title: t('compare.title', {'kind': _kind, 'vault': vault}),
      onBack: isBusy ? null : () => Navigator.pop(context),
      children: [
        if (_unsealed case final number?) ...[
          Text(t('compare.savedTo', {'vault': vault})),
          if (number > 0)
            Warning(
              title: t('locked.copiesLeft', {'number': number}),
              text: t('locked.copiesLeftAbout', {'number': number}),
            ),
          FilledButton(onPressed: () => Navigator.pop(context), child: Text(t('common.done'))),
        ] else if (_asks) ...[
          Text(t('locked.askAllAbout')),
          PasswordField(controller: _password, onSubmitted: _load),
          BusyButton(text: t('common.unlock'), isBusy: isBusy, onPressed: _load),
        ] else if (_result case final result?) ...[
          if (result.atMs case final ms?)
            Text(t('compare.copyFrom', {'kind': _kind, 'date': momentText(ms, withSeconds: true)})),
          if (result.needsNewerVersion)
            Warning(title: t('compare.newer'), text: t('compare.newerAbout'))
          else if (result.hasUnknown)
            Warning(title: t('compare.unknown'), text: t('compare.unknownAbout')),
          if (result.differences.isEmpty)
            Text(
              result.needsNewerVersion || result.hasUnknown
                  ? t('compare.newerSame')
                  : t('compare.same', {'vault': vault}),
            )
          else ...[
            if (current.isReadOnly)
              Text(t('errors.readOnly'))
            else if (!result.needsNewerVersion) ...[
              Text(t('compare.about', {'vault': vault})),
              Hint(t('compare.lost')),
            ],
            for (final entry in result.differences) ..._entry(entry, vault),
            if (!current.isReadOnly && !result.needsNewerVersion)
              BusyButton(
                text: t('compare.save', {'number': count}),
                isBusy: isBusy,
                onPressed: count == 0 || problem == Problem.changed ? null : _save,
              ),
          ],
        ] else if (isBusy)
          const LinearProgressIndicator(),
        if (problem case final error?) ...[
          ProblemText(error),
          if (!_asks) OutlinedButton(onPressed: isBusy ? null : _load, child: Text(t('compare.compare'))),
        ],
      ],
    );
  }
}

String fieldName(FieldKind kind) => switch (kind) {
  FieldKind.name => t('field.name'),
  FieldKind.account => t('field.account'),
  FieldKind.icon => t('field.icon'),
  FieldKind.colour => t('field.colour'),
  FieldKind.expiryDate => t('field.expiryDate'),
  FieldKind.website => t('field.websites'),
  FieldKind.notes => t('field.notes'),
  FieldKind.setupKey => t('field.otp'),
  FieldKind.password => t('field.password'),
  FieldKind.token => t('field.token'),
  FieldKind.passkey => t('field.sitePasskey'),
  FieldKind.recoveryCodes => t('field.siteRecoveryCodes'),
  FieldKind.usedRecoveryCodes => t('compare.usedCodes'),
};
