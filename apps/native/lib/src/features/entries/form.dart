import 'dart:async';
import 'dart:convert';

import 'package:material_ui/material_ui.dart' hide FormField;

import '../../app/shell.dart';
import '../../platform/clipboard.dart';
import '../../rust/dart/entries.dart' as api show EntryForm;
import '../../rust/dart/entries.dart';
import '../../ui/parts.dart';
import '../../ui/texts.dart';
import '../../ui/tile.dart';
import 'changed.dart';
import 'generator.dart';
import 'icon.dart';
import 'secret.dart';
import 'tidy.dart';

/// Adds or changes an entry. Everything in it is in a draft half a second later, and Rust saves the draft.
class EntryForm extends StatefulWidget {
  const EntryForm.add({super.key, required this.vault, required Kind this.kind}) : entry = null, draft = null;
  const EntryForm.edit({super.key, required this.vault, required String this.entry}) : kind = null, draft = null;

  /// Goes on with a form that is not saved. For a setup link that was scanned, [draftOfLink] makes one.
  const EntryForm.draft({super.key, required this.vault, required String this.draft}) : kind = null, entry = null;

  final String vault;
  final Kind? kind;
  final String? entry;
  final String? draft;

  @override
  State<EntryForm> createState() => _EntryFormState();
}

/// Keeps what a setup link says as a new entry that is not saved, before anything of it is shown. Throws a [LinkProblem]
/// if it is none.
Future<String> draftOfLink(String vault, String link) async => keepForm(
  vault: vault,
  form: await linkForm(link: link),
);

String linkProblemText(LinkProblem problem) => switch (problem) {
  LinkProblem.noLink => t('errors.notSetupKey'),
  LinkProblem.recoveryKit => sentences([t('import.kitTitle'), t('import.kitText')]),
  LinkProblem.export_ => t('import.exportTitle'),
  LinkProblem.unsupported => t('import.unsupportedText'),
};

class _EntryFormState extends State<EntryForm> {
  late final Future<(DraftForm, bool)> _begin = _read();

  Future<(DraftForm, bool)> _read() async {
    final EntryForm(:vault, :entry, :draft, :kind) = widget;
    final begin = draft != null
        ? await draftForm(vault: vault, draft: draft)
        : DraftForm(
            form: entry == null ? await newForm(kind: kind!) : await entryForm(vault: vault, entry: entry),
            hasCopied: false,
            isCopied: false,
          );
    final target = begin.form.entry;
    var optionalPassword = false;
    if (target != null) {
      final all = await entries(vault: vault);
      final found = all.where((item) => item.id == target).firstOrNull;
      optionalPassword = found != null && found.sitePasskey != null && !found.hasPassword;
    }
    return (begin, optionalPassword);
  }

  @override
  Widget build(BuildContext context) => FutureBuilder(
    future: _begin,
    builder: (context, begin) {
      if (begin.data case (final data, final optionalPassword)?) {
        return _Fields(vault: widget.vault, draft: widget.draft, begin: data, optionalPassword: optionalPassword);
      }
      if (begin.error case final problem?) {
        return FormPage(
          title: t('form.editTitleUnnamed'),
          onBack: () => Navigator.of(context).pop(),
          children: [ProblemText(problem)],
        );
      }
      return const Scaffold();
    },
  );
}

class _Fields extends StatefulWidget {
  const _Fields({required this.vault, required this.draft, required this.begin, required this.optionalPassword});

  final String vault;
  final String? draft;
  final DraftForm begin;
  final bool optionalPassword;

  @override
  State<_Fields> createState() => _FieldsState();
}

class _FieldsState extends State<_Fields> with Hiding {
  late final _form = widget.begin.form;
  late final _first = _form.values;
  late final _name = TextEditingController(text: _first.name);
  late final _account = TextEditingController(text: _first.account);
  late final _secret = TextEditingController(text: _first.secret);
  late final _period = TextEditingController(text: '${_first.period}');
  late final _notes = TextEditingController(text: _first.notes);
  late final _codes = TextEditingController(text: _first.recoveryCodes);
  final _website = TextEditingController();
  late List<Website> _websites = _first.websites;
  late Hash _hash = _first.hash;
  late int _digits = _first.digits;
  late int? _expiresOn = _first.expiresOn;
  late String? _icon = _first.icon;
  late int? _hue = _first.hue;

  /// A new entry has the colour of its name until the user picks one.
  late bool _hasOwnHue = !_isNew || widget.draft != null;
  bool _isPicking = false;

  /// Of an entry that exists, these are here only once the user shows them: what is saved then.
  String? _savedSecret;
  String? _savedNotes;
  String? _savedCodes;
  late bool _hasNotes = _first.notes != null;
  late bool _hasCodes = _first.recoveryCodes != null;
  bool _isShown = false;

  /// What [tidyCodes] has changed, before and after
  (String, String)? _untidied;

  /// The password that was copied last. A website can have it, so Rust keeps it.
  late String? _copied = widget.begin.isCopied ? _first.secret : null;
  late final bool _hadCopied = widget.begin.hasCopied;

  /// Another one than that of the page, if a new entry goes there
  late String _vault = widget.vault;
  late String? _draft = widget.draft;

  /// Drafts are written one after the other, and before the form is saved.
  Future<void> _writing = Future.value();
  Timer? _soon;
  bool _isKept = true;
  late final AppLifecycleListener _lifecycle;

  bool _isBusy = false;
  bool _isChecked = false;
  String? _secretError;
  String? _websiteError;
  Object? _problem;

  Kind get _kind => _form.kind;
  bool get _isNew => _form.entry == null;
  bool get _hasCopied => _hadCopied || _copied != null;

  /// Not the saved one
  bool get _isNewSecret => _secret.text.isNotEmpty && _secret.text != _savedSecret;

  int? get _nowHue => _hasOwnHue || _name.text.trim().isEmpty ? _hue : hueOf(name: _name.text);

  EntryValues _now({String? secret}) => EntryValues(
    name: _name.text,
    account: _account.text,
    // An empty field is one that nobody has filled. The saved secret stays.
    secret: secret ?? (_isNewSecret ? _secret.text : null),
    hash: _hash,
    digits: _digits,
    period: _seconds ?? _first.period,
    websites: _websites,
    expiresOn: _expiresOn,
    icon: _icon,
    hue: _nowHue,
    notes: _hasNotes && _notes.text != (_savedNotes ?? (_first.notes == null ? '' : null)) ? _notes.text : null,
    recoveryCodes: _hasCodes && _codes.text != (_savedCodes ?? (_first.recoveryCodes == null ? '' : null))
        ? _codes.text
        : null,
  );

  /// Nothing if it is wrong
  int? get _seconds {
    final seconds = int.tryParse(_period.text.trim()) ?? 0;
    return seconds >= 1 && seconds <= 300 ? seconds : null;
  }

  bool get _isChanged =>
      // It was not saved then either.
      widget.draft != null ||
      _website.text.trim().isNotEmpty ||
      _seconds == null ||
      _encoded(_now()) != _encoded(_first);

  static String _encoded(EntryValues values) => jsonEncode([
    values.name,
    values.account,
    values.secret,
    values.hash.name,
    values.digits,
    values.period,
    for (final website in values.websites) [website.address, website.subdomains],
    values.expiresOn,
    values.icon,
    values.hue,
    values.notes,
    values.recoveryCodes,
  ]);

  @override
  void initState() {
    super.initState();
    // The system can end the app at any moment from then on.
    _lifecycle = AppLifecycleListener(
      onInactive: () {
        if (!_isBusy) unawaited(_keep());
      },
    );
  }

  @override
  void dispose() {
    _soon?.cancel();
    _lifecycle.dispose();
    for (final field in [_name, _account, _secret, _period, _notes, _codes, _website]) {
      field.dispose();
    }
    super.dispose();
  }

  void _changed() {
    setState(() {
      _secretError = null;
      _websiteError = null;
      _problem = null;
    });
    _soon?.cancel();
    _soon = Timer(const Duration(milliseconds: 500), () => unawaited(_keep()));
  }

  /// Puts what is in the form into its draft, or these values. Gives whether that is there.
  Future<bool> _keep([EntryValues? values]) async {
    _soon?.cancel();
    final isNeeded = values != null || _isChanged || _hasCopied;
    final form = api.EntryForm(kind: _kind, entry: _form.entry, start: _form.start, values: values ?? _now());
    var isKept = false;
    _writing = _writing.then((_) async {
      try {
        if (isNeeded) {
          _draft = await keepForm(vault: _vault, draft: _draft, form: form);
        } else if (_draft case final draft?) {
          await dropDraft(vault: _vault, draft: draft);
          _draft = null;
        }
        isKept = true;
      } catch (_) {
        // The user still has the form, unless the vault was locked.
      }
    });
    await _writing;
    if (mounted && isKept != _isKept) setState(() => _isKept = isKept);
    return isKept;
  }

  @override
  void hide() {
    if (mounted) setState(() => _isShown = false);
  }

  Future<void> _run(Future<void> Function() work) async {
    if (_isBusy) return;
    setState(() {
      _isBusy = true;
      _problem = null;
    });
    try {
      await work();
    } catch (error) {
      if (mounted) setState(() => _problem = error);
    } finally {
      if (mounted) setState(() => _isBusy = false);
    }
  }

  Future<void> _leave() => _run(() async {
    if ((_isChanged || _hasCopied) && !await _keep() || !mounted) return;
    Navigator.pop(context);
  });

  Future<void> _discard() => _run(() async {
    if (!await ask(
      context,
      title: t('form.discardTitle'),
      text: sentences([if (_hasCopied) t('form.discardPassword'), t('form.noUndo')]),
      yes: t('form.discard'),
      no: t('form.keepEditing'),
    )) {
      return;
    }
    _soon?.cancel();
    await _writing;
    if (_draft case final draft?) await dropDraft(vault: _vault, draft: draft);
    if (mounted) Navigator.pop(context);
  });

  Future<void> _move(String to) => _run(() async {
    if (to == _vault) return;
    if (!await _keep()) return;
    if (_draft case final draft?) _draft = await moveDraft(vault: _vault, draft: draft, to: to);
    _vault = to;
  });

  Future<void> _generate() => _run(() async {
    final password = await Navigator.of(context).push<String>(
      MaterialPageRoute(
        builder: (_) => GeneratorPage(keep: (password) => _keep(_now(secret: password))),
      ),
    );
    if (!mounted) return;
    if (password != null) {
      _secret.text = password;
      _isShown = false;
    }
    await _keep();
  });

  Future<void> _copy() => _run(() async {
    if (!await _keep()) return;
    await copyFromDraft(_vault, _draft!);
    _copied = _secret.text;
    if (mounted) {
      ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(t('entry.copied', {'kind': 'password'}))));
    }
  });

  Future<void> _show(bool show) => _run(() async {
    if (!show) return hide();
    if (!_isNew && _secret.text.isEmpty) {
      _savedSecret = await entrySecret(vault: _vault, entry: _form.entry!, what: FormField.secret);
      if (!mounted) return;
      _secret.text = _savedSecret!;
    }
    _isShown = true;
    hideLater();
  });

  Future<void> _more(FormField field) => _run(() async {
    final text = _isNew ? '' : await entrySecret(vault: _vault, entry: _form.entry!, what: field);
    if (!mounted) return;
    if (field == FormField.notes) {
      _savedNotes = _notes.text = text;
      _hasNotes = true;
    } else {
      _savedCodes = _codes.text = text;
      _hasCodes = true;
    }
    _isShown = true;
    hideLater();
  });

  bool _addWebsite() {
    final address = websiteAddress(text: _website.text);
    if (address == null || !address.startsWith('https://')) {
      setState(() => _websiteError = address == null ? t('form.enterWebsite') : t('form.httpsOnly'));
      return false;
    }
    if (_websites.any((site) => site.address == address)) {
      setState(() => _websiteError = t('form.websiteTwice', {'website': address}));
      return false;
    }
    _websites = [..._websites, Website(address: address, subdomains: false)];
    _website.clear();
    _changed();
    return true;
  }

  Future<void> _save() => _run(() async {
    _isChecked = true;
    if (_website.text.trim().isNotEmpty && !_addWebsite()) return;
    if (_name.text.trim().isEmpty || _seconds == null || !fits(_codes.text)) return;
    if (!await _keep(_now())) return;
    IfGone? gone;
    while (mounted) {
      final answer = await saveForm(vault: _vault, draft: _draft!, gone: gone);
      if (!mounted) return;
      switch (answer.outcome) {
        case Outcome.saved:
          Navigator.pop(context);
          return;
        case Outcome.noSecret:
        case Outcome.noSetupKey:
          _secretError = answer.outcome == Outcome.noSecret
              ? t('form.enterSecret', {'kind': _kind.name})
              : t('errors.notSetupKey');
          return;
        case Outcome.inTrash:
        case Outcome.erased:
          final trash = answer.outcome == Outcome.inTrash;
          if (!await ask(
            context,
            title: trash ? t('form.inTrashTitleUnnamed') : t('form.erasedTitleUnnamed'),
            text: trash ? t('form.inTrashAbout') : t('form.erasedAbout'),
            yes: trash ? t('form.restoreAndSave') : t('form.saveAsNew'),
            no: t('form.keepEditing'),
          )) {
            return;
          }
          gone = trash ? IfGone.restore : IfGone.saveAsNew;
        case Outcome.changed:
          final form = answer.form!;
          final fields = await Navigator.of(context).push<Set<FormField>>(
            MaterialPageRoute(
              builder: (_) =>
                  ChangedElsewhere(vault: _vault, form: form, theirs: answer.theirs!, fields: answer.fields),
            ),
          );
          if (fields == null || !mounted) return;
          _draft = await keepForm(vault: _vault, draft: _draft, form: resolve(form, answer.theirs!, fields));
      }
    }
  });

  Future<void> _date() async {
    final first = DateTime(1970);
    final last = DateTime(9999, 12, 31);
    final day = _expiresOn == null ? DateTime.now() : dateOfDay(_expiresOn!);
    final picked = await showDatePicker(
      context: context,
      useRootNavigator: false,
      firstDate: first,
      lastDate: last,
      initialDate: day.isBefore(first) || day.isAfter(last) ? null : day,
    );
    if (picked == null || !mounted) return;
    _expiresOn =
        DateTime.utc(picked.year, picked.month, picked.day).millisecondsSinceEpoch ~/ Duration.millisecondsPerDay;
    _changed();
  }

  Widget _text(TextEditingController controller, String label, {String? error, bool multiline = false}) => NoCopy(
    child: TextField(
      controller: controller,
      enableIMEPersonalizedLearning: false,
      enableSuggestions: false,
      autocorrect: false,
      contextMenuBuilder: pasteMenu,
      minLines: multiline ? 3 : 1,
      maxLines: multiline ? null : 1,
      decoration: InputDecoration(labelText: label, errorText: error),
      onChanged: (_) => _changed(),
    ),
  );

  List<Widget> _sites() => [
    Section(t('form.fillOn')),
    for (final site in _websites)
      if (canCoverSubdomains(address: site.address))
        CheckboxListTile(
          contentPadding: EdgeInsets.zero,
          title: Text(site.address),
          subtitle: Text(t('form.andSubdomains')),
          value: site.subdomains,
          onChanged: (value) {
            _websites = [
              for (final other in _websites) other == site ? Website(address: site.address, subdomains: value!) : other,
            ];
            _changed();
          },
          secondary: IconButton(
            tooltip: t('form.removeWebsite', {'website': site.address}),
            icon: const Icon(Icons.remove_circle_outline),
            onPressed: () {
              _websites = [..._websites]..remove(site);
              _changed();
            },
          ),
        )
      else
        ListTile(
          contentPadding: EdgeInsets.zero,
          title: Text(site.address),
          trailing: IconButton(
            tooltip: t('form.removeWebsite', {'website': site.address}),
            icon: const Icon(Icons.remove_circle_outline),
            onPressed: () {
              _websites = [..._websites]..remove(site);
              _changed();
            },
          ),
        ),
    TextField(
      controller: _website,
      keyboardType: TextInputType.url,
      enableIMEPersonalizedLearning: false,
      autocorrect: false,
      onChanged: (_) => _changed(),
      onSubmitted: (_) => _addWebsite(),
      decoration: InputDecoration(
        labelText: t('form.website'),
        errorText: _websiteError,
        suffixIcon: IconButton(onPressed: _addWebsite, icon: const Icon(Icons.add), tooltip: t('form.addWebsite')),
      ),
    ),
  ];

  List<Widget> _extra(TextEditingController controller, FormField field, bool open, String label, String add) => [
    if (!open)
      OutlinedButton(onPressed: () => _more(field), child: Text(_isNew ? add : label))
    else if (!_isShown)
      OutlinedButton(onPressed: () => _show(true), child: Text(t('entry.showWhat', {'what': label})))
    else ...[
      _text(
        controller,
        label,
        multiline: true,
        error: field == FormField.recoveryCodes && !fits(controller.text) ? t('form.tooManyCodes') : null,
      ),
      if (field == FormField.recoveryCodes) ...[
        Hint(t('form.recoveryCodesHint')),
        if (_untidied case (final old, final after) when after == controller.text)
          TextButton(
            onPressed: () {
              controller.text = old;
              _untidied = null;
              _changed();
            },
            child: Text(t('form.undoTidy')),
          )
        else if (tidyCodes(controller.text) case final clean?)
          TextButton(
            onPressed: () {
              _untidied = (controller.text, clean);
              controller.text = clean;
              _changed();
            },
            child: Text(t('form.tidyCodes')),
          ),
      ],
      TextButton(onPressed: hide, child: Text(t('common.hide'))),
    ],
  ];

  @override
  Widget build(BuildContext context) {
    final vaults = {
      for (final vault in Shell.of(context).vaults)
        if (vault.isOpen) vault.id: nameOf(vault),
    };
    return AbsorbPointer(
      absorbing: _isBusy,
      child: FormPage(
        title: _isNew ? t('form.addTitle', {'kind': _kind.name}) : t('form.editTitleUnnamed'),
        onBack: _leave,
        picture: EntryTile(name: _name.text, icon: _icon, hue: _nowHue),
        actions: [if (_isChanged || _hasCopied) TextButton(onPressed: _discard, child: Text(t('form.discard')))],
        bottom: BusyButton(text: t('common.save'), isBusy: _isBusy, onPressed: _save),
        children: [
          if (!_isKept) ProblemText.text(t('form.notKept')),
          if (_problem case final problem?) ProblemText(problem),
          if (_isNew && vaults.length > 1)
            Choose<String>(
              key: ValueKey(_vault),
              label: t('vault.label'),
              value: _vault,
              all: vaults,
              onChanged: (to) {
                _move(to);
              },
            ),
          _text(_name, t('field.name'), error: _isChecked && _name.text.trim().isEmpty ? t('form.giveName') : null),
          _text(_account, _kind == Kind.token ? t('field.usedFor') : t('field.account')),
          TextButton(onPressed: () => setState(() => _isPicking = !_isPicking), child: Text(t('form.changeIcon'))),
          if (_isPicking)
            IconPicker(
              name: _name.text,
              icon: _icon,
              hue: _nowHue,
              onIcon: (icon) {
                _icon = icon;
                _changed();
              },
              onHue: (hue) {
                _hasOwnHue = true;
                _hue = hue;
                _changed();
              },
            ),
          PasswordField(
            controller: _secret,
            label: widget.optionalPassword ? t('sitePasskeys.optionalPassword') : nameOfSecret(_kind),
            error: _secretError,
            isShown: _isShown,
            onShown: _show,
            onChanged: _changed,
            placeholder: _isNew ? null : '••••••••',
            hint: _isNew ? null : t('form.changeSecret', {'kind': _kind.name}),
          ),
          if (_kind == Kind.password) ...[
            Wrap(
              children: [
                OutlinedButton(onPressed: _generate, child: Text(t('form.generate'))),
                if (_isNewSecret) TextButton(onPressed: _copy, child: Text(t('form.copyPassword'))),
              ],
            ),
            if (_hasCopied) Hint(_copied == _secret.text ? t('form.copiedUnsaved') : t('form.copiedBefore')),
            ..._sites(),
          ],
          if (_kind == Kind.code)
            ExpansionTile(
              title: Text(t('form.advanced')),
              children: [
                Choose<Hash>(
                  label: t('field.algorithm'),
                  value: _hash,
                  all: hashNames,
                  onChanged: (hash) {
                    _hash = hash;
                    _changed();
                  },
                ),
                Choose<int>(
                  label: t('field.digitsOfCode'),
                  value: _digits,
                  all: {
                    for (final n in [6, 7, 8]) n: t('field.digits', {'number': n}),
                  },
                  onChanged: (n) {
                    _digits = n;
                    _changed();
                  },
                ),
                _text(_period, t('field.period'), error: _seconds == null ? t('form.wrongPeriod') : null),
              ],
            ),
          if (_kind == Kind.token)
            ListTile(
              title: Text(t('form.expiresOn')),
              subtitle: Text(_expiresOn == null ? t('field.noDate') : dayText(_expiresOn!)),
              onTap: _date,
              trailing: _expiresOn == null
                  ? const Icon(Icons.calendar_today)
                  : IconButton(
                      tooltip: t('field.noDate'),
                      icon: const Icon(Icons.clear),
                      onPressed: () {
                        _expiresOn = null;
                        _changed();
                      },
                    ),
            ),
          ..._extra(_notes, FormField.notes, _hasNotes, t('field.notes'), t('form.addNotes')),
          if (_kind != Kind.token)
            ..._extra(
              _codes,
              FormField.recoveryCodes,
              _hasCodes,
              t('field.siteRecoveryCodes'),
              t('form.addRecoveryCodes'),
            ),
        ],
      ),
    );
  }
}
