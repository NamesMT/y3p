import 'dart:async';
import 'dart:convert';

import 'package:material_ui/material_ui.dart';

import 'parts.dart';
import 'rust/dart/entries.dart';
import 'rust/dart/keys.dart';
import 'rust/problem.dart';
import 'texts.dart';

/// What a form begins with.
class FormStart {
  const FormStart({this.entry, required this.before, this.now, this.draft});

  /// For a new entry
  FormStart.create(Kind kind) : this(before: emptyValues(kind));

  /// Of a draft that was left. Nothing if this version can't read it.
  static FormStart? ofDraft(Draft draft) {
    try {
      final json = jsonDecode(draft.contents!) as Map<String, dynamic>;
      return FormStart(
        entry: json['entry'] as String?,
        before: _values(json['before'] as Map<String, dynamic>),
        now: _values(json['now'] as Map<String, dynamic>),
        draft: draft.id,
      );
    } catch (_) {
      return null;
    }
  }

  /// Nothing for a new one
  final String? entry;

  /// As it was saved when the form was opened
  final EntryValues before;

  /// As the user left it
  final EntryValues? now;
  final String? draft;

  /// Of what the user has not saved
  String get draftName {
    final EntryValues(:kind, :name) = now ?? before;
    final values = {'kind': kind.name, 'name': name};
    if (entry != null) return t('form.draftEditedOf', {...values, 'name': before.name});
    return name.isEmpty ? t('form.draftNew', {'kind': kind.name}) : t('form.draftNewOf', {...values});
  }

  String write(EntryValues now) => jsonEncode({'entry': entry, 'before': _json(before), 'now': _json(now)});
}

EntryValues emptyValues(Kind kind) => EntryValues(
  kind: kind,
  name: '',
  account: '',
  secret: '',
  hash: Hash.sha1,
  digits: 6,
  period: 30,
  websites: const [],
  notes: '',
);

Map<String, Object?> _json(EntryValues values) => {
  'kind': values.kind.name,
  'name': values.name,
  'account': values.account,
  'secret': values.secret,
  'hash': values.hash.name,
  'digits': values.digits,
  'period': values.period,
  'websites': [
    for (final website in values.websites) [website.address, website.subdomains],
  ],
  'notes': values.notes,
};

EntryValues _values(Map<String, dynamic> json) => EntryValues(
  kind: Kind.values.byName(json['kind'] as String),
  name: json['name'] as String,
  account: json['account'] as String,
  secret: json['secret'] as String,
  hash: Hash.values.byName(json['hash'] as String),
  digits: json['digits'] as int,
  period: json['period'] as int,
  websites: [
    for (final website in (json['websites'] as List).cast<List<dynamic>>())
      Website(address: website[0] as String, subdomains: website[1] as bool),
  ],
  notes: json['notes'] as String,
);

/// The address as a browser writes it, such as `https://example.com`. Nothing if it is none.
String? websiteOf(String typed) {
  final text = typed.trim();
  final uri = Uri.tryParse(text.contains('://') ? text : 'https://$text');
  if (uri == null || !(uri.isScheme('https') || uri.isScheme('http')) || uri.userInfo.isNotEmpty) return null;
  // A browser gives the letters of other scripts in another form, which Dart can't make.
  final isPlain = RegExp(r'^[a-z0-9]([a-z0-9-]*[a-z0-9])?(\.[a-z0-9]([a-z0-9-]*[a-z0-9])?)+$').hasMatch(uri.host);
  return isPlain ? uri.origin : null;
}

/// Adds or changes an entry. Everything in it is in a draft half a second later.
class EntryForm extends StatefulWidget {
  const EntryForm({super.key, required this.vault, required this.start});

  final String vault;
  final FormStart start;

  @override
  State<EntryForm> createState() => _EntryFormState();
}

class _EntryFormState extends State<EntryForm> {
  late final EntryValues _first = widget.start.now ?? widget.start.before;
  late final _name = TextEditingController(text: _first.name);
  late final _account = TextEditingController(text: _first.account);
  late final _secret = TextEditingController(text: _first.secret);
  late final _period = TextEditingController(text: '${_first.period}');
  late final _notes = TextEditingController(text: _first.notes);
  final _website = TextEditingController();
  late List<Website> _websites = _first.websites;
  late Hash _hash = _first.hash;
  late int _digits = _first.digits;

  late String? _draft = widget.start.draft;

  /// Drafts are written one after the other, and before the form is saved.
  Future<void> _writing = Future.value();
  Timer? _soon;
  late final AppLifecycleListener _lifecycle;

  bool _isShown = false;
  bool _isBusy = false;
  bool _isChecked = false;
  String? _secretError;
  String? _websiteError;
  Object? _problem;

  Kind get _kind => _first.kind;
  bool get _isNew => widget.start.entry == null;

  EntryValues _now({String? secret}) => EntryValues(
    kind: _kind,
    name: _name.text.trim(),
    account: _account.text.trim(),
    secret: secret ?? _secret.text,
    hash: _hash,
    digits: _digits,
    period: int.tryParse(_period.text.trim()) ?? 0,
    websites: _websites,
    notes: _notes.text,
  );

  bool get _isChanged =>
      _website.text.isNotEmpty || jsonEncode(_json(_now())) != jsonEncode(_json(widget.start.before));

  @override
  void initState() {
    super.initState();
    // Android can end the app at any moment from then on.
    _lifecycle = AppLifecycleListener(onInactive: () => unawaited(_keep()));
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

  /// Gives whether everything is in the draft.
  Future<bool> _keep({String? secret}) async {
    _soon?.cancel();
    if (secret == null && !_isChanged) return true;
    final contents = widget.start.write(_now(secret: secret));
    var isKept = false;
    _writing = _writing.then((_) async {
      try {
        final draft = _draft;
        if (draft == null) {
          _draft = await addDraft(vault: widget.vault, contents: contents);
        } else {
          await saveDraft(vault: widget.vault, draft: draft, contents: contents);
        }
        isKept = true;
      } catch (_) {
        // The user still has the form, unless the vault was locked.
      }
    });
    await _writing;
    return isKept;
  }

  Future<void> _generate() async {
    try {
      final password = await randomPassword();
      // First it is kept: the website can have it before the form is saved.
      if (!await _keep(secret: password)) throw Problem.unavailable;
      if (!mounted) return;
      _secret.text = password;
      setState(() {
        _isShown = true;
        _secretError = null;
      });
    } catch (problem) {
      if (mounted) setState(() => _problem = problem);
    }
  }

  bool _addWebsite() {
    if (_website.text.trim().isEmpty) return true;
    final address = websiteOf(_website.text);
    if (address == null) {
      setState(() => _websiteError = t('form.enterWebsite'));
      return false;
    }
    if (!_websites.any((website) => website.address == address)) {
      _websites = [..._websites, Website(address: address, subdomains: false)];
    }
    _website.clear();
    _changed();
    return true;
  }

  Future<void> _save() async {
    if (_isBusy) return;
    final period = int.tryParse(_period.text.trim()) ?? 0;
    setState(() {
      _isChecked = true;
      // An entry with only a passkey has no password.
      if (_secret.text.trim().isEmpty && (_isNew || widget.start.before.secret.isNotEmpty)) {
        _secretError = t('form.enterSecret', {'kind': _kind.name});
      }
    });
    if (!_addWebsite() || _secretError != null || _name.text.trim().isEmpty) return;
    if (_kind == Kind.code && (period < 1 || period > 300)) return;
    setState(() {
      _isBusy = true;
      _problem = null;
    });
    _soon?.cancel();
    try {
      await _writing;
      await saveEntry(
        vault: widget.vault,
        entry: widget.start.entry,
        draft: _draft,
        before: widget.start.before,
        now: _now(),
      );
      if (mounted) Navigator.of(context).pop();
    } catch (problem) {
      if (!mounted) return;
      // It was saved already, and the answer got lost.
      if (problem == Problem.noDraft) return Navigator.of(context).pop();
      setState(() {
        _isBusy = false;
        if (problem == Problem.typingMistake) {
          _secretError = t('errors.notSetupKey');
        } else {
          _problem = problem;
        }
      });
    }
  }

  Future<void> _leave() async {
    if (_isBusy) return;
    if (_isChanged) {
      final isSure = await ask(
        context,
        title: t('form.discardTitle'),
        text: sentences([t('form.discardPassword'), t('form.noUndo')]),
        yes: t('form.discard'),
        no: t('form.keepEditing'),
      );
      if (!isSure || !mounted) return;
    }
    _soon?.cancel();
    await _writing;
    if (_draft case final draft?) {
      try {
        await dropDraft(vault: widget.vault, draft: draft);
      } catch (_) {
        // It stays in the list.
      }
    }
    if (mounted) Navigator.of(context).pop();
  }

  @override
  void dispose() {
    _soon?.cancel();
    _lifecycle.dispose();
    for (final field in [_name, _account, _secret, _period, _notes, _website]) {
      field.dispose();
    }
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final period = int.tryParse(_period.text.trim()) ?? 0;
    return FormPage(
      title: _isNew
          ? t('form.addTitle', {'kind': _kind.name})
          : t('form.editTitle', {'name': widget.start.before.name}),
      onBack: () => unawaited(_leave()),
      children: [
        TextField(
          controller: _name,
          decoration: InputDecoration(
            labelText: t('field.name'),
            errorText: _isChecked && _name.text.trim().isEmpty ? t('form.giveName') : null,
          ),
          onChanged: (_) => _changed(),
        ),
        TextField(
          controller: _account,
          autocorrect: false,
          enableIMEPersonalizedLearning: false,
          decoration: InputDecoration(labelText: t('field.account')),
          onChanged: (_) => _changed(),
        ),
        PasswordField(
          controller: _secret,
          label: switch (_kind) {
            Kind.password => t('field.password'),
            Kind.token => t('field.token'),
            _ => t('field.otp'),
          },
          hint: _kind == Kind.code ? t('native.setupKeyHint') : null,
          error: _secretError,
          isShown: _isShown,
          onShown: (isShown) => setState(() => _isShown = isShown),
          onChanged: _changed,
        ),
        if (_kind == Kind.password)
          OutlinedButton(onPressed: _isBusy ? null : _generate, child: Text(t('generator.title'))),
        if (_kind == Kind.code)
          ExpansionTile(
            title: Text(t('form.advanced')),
            subtitle: Text(t('form.advancedAbout')),
            childrenPadding: const EdgeInsets.symmetric(vertical: 12),
            children: [
              DropdownMenu<Hash>(
                label: Text(t('field.algorithm')),
                expandedInsets: EdgeInsets.zero,
                initialSelection: _hash,
                dropdownMenuEntries: const [
                  DropdownMenuEntry(value: Hash.sha1, label: 'SHA-1'),
                  DropdownMenuEntry(value: Hash.sha256, label: 'SHA-256'),
                  DropdownMenuEntry(value: Hash.sha512, label: 'SHA-512'),
                ],
                onSelected: (hash) {
                  _hash = hash ?? _hash;
                  _changed();
                },
              ),
              const SizedBox(height: 16),
              DropdownMenu<int>(
                label: Text(t('field.digitsOfCode')),
                expandedInsets: EdgeInsets.zero,
                initialSelection: _digits,
                dropdownMenuEntries: [
                  for (final digits in const [6, 7, 8]) DropdownMenuEntry(value: digits, label: '$digits'),
                ],
                onSelected: (digits) {
                  _digits = digits ?? _digits;
                  _changed();
                },
              ),
              const SizedBox(height: 16),
              TextField(
                controller: _period,
                keyboardType: TextInputType.number,
                decoration: InputDecoration(
                  labelText: t('field.period'),
                  errorText: period < 1 || period > 300 ? t('form.wrongPeriod') : null,
                ),
                onChanged: (_) => _changed(),
              ),
            ],
          ),
        for (final website in _websites)
          Row(
            children: [
              Expanded(child: Text(website.address)),
              IconButton(
                onPressed: () {
                  _websites = _websites.where((other) => other != website).toList();
                  _changed();
                },
                icon: const Icon(Icons.close),
                tooltip: t('form.removeWebsite', {'website': website.address}),
              ),
            ],
          ),
        TextField(
          controller: _website,
          keyboardType: TextInputType.url,
          autocorrect: false,
          decoration: InputDecoration(
            labelText: _websites.isEmpty ? t('form.website') : t('form.anotherWebsite'),
            helperText: _kind == Kind.password ? t('form.httpsOnly') : null,
            errorText: _websiteError,
            suffixIcon: IconButton(onPressed: _addWebsite, icon: const Icon(Icons.add), tooltip: t('form.addWebsite')),
          ),
          onChanged: (_) => _changed(),
          onSubmitted: (_) => _addWebsite(),
        ),
        TextField(
          controller: _notes,
          minLines: 2,
          maxLines: 8,
          enableIMEPersonalizedLearning: false,
          decoration: InputDecoration(labelText: t('field.notes')),
          onChanged: (_) => _changed(),
        ),
        if (_problem case final problem?) ProblemText(problem, title: t('common.notSaved')),
        FilledButton(onPressed: _isBusy ? null : _save, child: Text(_isBusy ? t('common.saving') : t('common.save'))),
      ],
    );
  }
}
