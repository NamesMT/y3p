import 'dart:async';
import 'dart:typed_data';

import 'package:material_ui/material_ui.dart';

import 'form.dart';
import 'parts.dart';
import 'rust/dart/entries.dart';
import 'rust/dart/transfer.dart';
import 'rust/problem.dart';
import 'shell.dart';
import 'system.dart';
import 'texts.dart';

class ImportPage extends StatefulWidget {
  const ImportPage({super.key, required this.vault});
  final String vault;

  @override
  State<ImportPage> createState() => _ImportPageState();
}

class _ImportPageState extends State<ImportPage> with Try {
  final _links = TextEditingController();
  final _password = TextEditingController();
  final _chosen = <int>{};
  int? _token;
  String? _file;
  String? _error;
  bool _encrypted = false;
  Review? _review;
  int? _saved;

  @override
  void dispose() {
    if (_token case final token?) {
      unawaited(stopReading(token));
      unawaited(endTransfer(token: token));
    }
    _links.dispose();
    _password.dispose();
    super.dispose();
  }

  Future<void> _read(String source, {bool retry = false, bool authenticator = false}) => attempt(() async {
    _error = null;
    if (!retry && (source == 'file' || source == 'picture')) {
      final file = await pickDocument();
      if (!mounted || file == null) return;
      _file = file;
    }
    if (_review == null && !retry) {
      final token = await beginTransfer(vault: widget.vault, authenticator: authenticator);
      if (!mounted) {
        await endTransfer(token: token);
        return;
      }
      _token = token;
    }
    final token = _token!;
    final answer = await readSource(
      token,
      source,
      file: _file,
      links: source == 'links' ? _links.text : null,
      password: retry ? _password.text : null,
      again: retry && _review != null,
    );
    if (!mounted) return;
    _password.clear();
    if (answer == null) return;
    if (answer == 'NeedsPassword' || answer == 'WrongPassword') {
      _encrypted = true;
      if (answer == 'WrongPassword') _error = t('import.passwordWrong');
      return;
    }
    if (!const ['List', 'Part', 'Form'].contains(answer)) {
      _error = _message(answer);
      return;
    }
    _links.clear();
    _encrypted = false;
    final review = await reviewImport(token: token);
    if (!mounted) return;
    if (review.form case final form?) {
      final before = emptyValues(form.kind);
      final contents = FormStart(before: before).write(form);
      final draft = await addDraft(vault: widget.vault, contents: contents);
      if (!mounted) return;
      final start = FormStart(before: before, now: form, draft: draft);
      Navigator.of(context).pushReplacement(
        MaterialPageRoute<void>(
          builder: (_) => EntryForm(vault: widget.vault, start: start),
        ),
      );
    } else {
      _show(review);
    }
  });

  void _show(Review review) {
    _review = review;
    _chosen.clear();
    for (final (i, row) in review.rows.indexed) {
      if (row.chosen && !row.refused) _chosen.add(i);
    }
  }

  Future<void> _save() => attempt(() async {
    _error = null;
    try {
      _saved = await saveImport(token: _token!, chosen: Uint32List.fromList(_chosen.toList()));
    } on Problem catch (error) {
      if (error != Problem.maybeSaved) rethrow;
      _show(await reviewImport(token: _token!));
      _error = t('import.interrupted');
    }
  });

  List<Widget> _sources() => [
    Text(t('import.sourcesAbout')),
    FilledButton.icon(
      onPressed: isBusy ? null : () => _read('camera'),
      icon: const Icon(Icons.qr_code_scanner),
      label: Text(t('scan.codesTitle')),
    ),
    OutlinedButton(onPressed: isBusy ? null : () => _read('picture'), child: Text(t('form.openPicture'))),
    TextField(
      controller: _links,
      autocorrect: false,
      enableSuggestions: false,
      enableIMEPersonalizedLearning: false,
      minLines: 1,
      maxLines: 4,
      decoration: InputDecoration(labelText: t('scan.link'), helperText: t('scan.linkHint'), helperMaxLines: 4),
    ),
    OutlinedButton(onPressed: isBusy ? null : () => _read('links'), child: Text(t('scan.readLink'))),
    Section(t('import.openFile')),
    Text(t('import.fileAbout')),
    OutlinedButton(onPressed: isBusy ? null : () => _read('file'), child: Text(t('import.openFile'))),
    OutlinedButton(
      onPressed: isBusy ? null : () => _read('file', authenticator: true),
      child: Text(t('import.fromAuthenticator')),
    ),
  ];

  List<Widget> _unlock() => [
    Section(t(_review == null ? 'import.passwordTitle' : 'import.otherPassword')),
    if (_review != null) Text(t('import.lockedAbout')),
    TextField(
      controller: _password,
      obscureText: true,
      autocorrect: false,
      enableSuggestions: false,
      decoration: InputDecoration(labelText: t('import.passwordLabel')),
    ),
    FilledButton(onPressed: isBusy ? null : () => _read('file', retry: true), child: Text(t('import.open'))),
  ];

  List<Widget> _list(Review review) => [
    if (review.count > 0) Text(t('import.scanned', {'number': review.scanned, 'count': review.count})),
    if (review.scanned < review.count) ...[
      Text(t('scan.showNext')),
      FilledButton(onPressed: isBusy ? null : () => _read('camera'), child: Text(t('scan.start'))),
      OutlinedButton(onPressed: isBusy ? null : () => _read('picture'), child: Text(t('form.openPicture'))),
    ],
    if (review.unread.isNotEmpty)
      Warning(title: t('import.unreadTitle'), text: [...review.unread, t('import.unreadAbout')].join('\n')),
    if (review.locked > 0) ..._unlock(),
    if (review.rows.isEmpty) Text(t('import.noEntries')),
    for (final (i, row) in review.rows.indexed)
      CheckboxListTile(
        value: _chosen.contains(i),
        onChanged: row.refused || isBusy
            ? null
            : (yes) => setState(() {
                if (yes == true) {
                  _chosen.add(i);
                } else {
                  _chosen.remove(i);
                }
              }),
        title: Text(row.name.isEmpty ? t('import.unnamed', {'number': i + 1}) : row.name),
        subtitle: Text(_description(row)),
      ),
    FilledButton(
      onPressed: isBusy || _chosen.isEmpty ? null : _save,
      child: Text(t('import.importEntries', {'number': _chosen.length})),
    ),
  ];

  @override
  Widget build(BuildContext context) {
    final vault = Shell.of(context).vault(widget.vault);
    return FormPage(
      title: vault == null ? t('page.import') : t('import.into', {'vault': nameOf(vault)}),
      onBack: () => Navigator.of(context).pop(),
      children: [
        if (isBusy) const LinearProgressIndicator(),
        if (_error case final message?) ProblemText.text(message),
        if (problem case final error?) ProblemText(error),
        if (_saved case final saved?) ...[
          Section(t('import.addedEntries', {'number': saved})),
          Text(t('import.backUpEntries')),
          Text(t('import.cleanUpLater')),
          FilledButton(onPressed: () => Navigator.of(context).pop(), child: Text(t('common.done'))),
        ] else if (_review case final review?)
          ..._list(review)
        else if (_encrypted)
          ..._unlock()
        else
          ..._sources(),
      ],
    );
  }
}

String _description(ImportRow row) {
  String detail(String name) => t('import.detail', {'what': name[0].toLowerCase() + name.substring(1)});
  final values = {
    'named': row.other.isEmpty ? 'no' : 'yes',
    'name': row.other,
    'differs': row.differences.isEmpty ? 'no' : 'yes',
    'details': row.differences.map(detail).join(', '),
  };
  final status = switch (row.status) {
    'Same' => t('import.already', {...values, 'place': row.inTrash ? 'trash' : 'here'}),
    'Repeated' => t('import.repeated', {...values}),
    'SameName' => t('import.sameName'),
    'New' => t('import.new'),
    'OtherPassword' => t('import.passwordReason'),
    'Counter' => t('import.counterReason'),
    'Steam' => t('import.steamReason'),
    'Algorithm' => t('import.algorithmReason'),
    'Digits' => t('import.digitsReason'),
    'Period' => t('import.periodReason'),
    'Secret' => t('import.secretReason'),
    'SecretInText' => t('import.secretInTextReason'),
    'UnknownType' => t('import.unknownTypeReason'),
    'NoPassword' => t('import.noPasswordReason'),
    'Passkey' => t('import.passkeyReason'),
    'Note' => t('import.noteReason'),
    'Card' => t('import.cardReason'),
    'Identity' => t('import.identityReason'),
    'SshKey' => t('import.sshKeyReason'),
    'Document' => t('import.documentReason'),
    'TooLong' => t('import.tooLongReason'),
    _ => t('import.unreadableReason'),
  };
  return [
    ?row.account,
    ...row.websites,
    status,
    if (row.archived) t('import.archivedInFile'),
    if (row.trashed) t('import.inTrashOfFile'),
    if (row.omitted.isNotEmpty)
      t('import.withoutWebsites', {'number': row.omitted.length, 'websites': row.omitted.join(', ')}),
    if (row.lost > 0) t('import.withoutVersions', {'number': row.lost}),
    if (row.lacks.contains('Fields')) t('import.withoutFields'),
    if (row.lacks.contains('Passkeys')) t('import.withoutPasskeys'),
    if (row.lacks.contains('WebsiteRules')) t('import.withoutWebsiteRules'),
  ].join('\n');
}

String _message(String answer) => switch (answer) {
  'Camera' => t('scan.cameraInUse'),
  'FileChanged' => t('import.fileChanged'),
  'NotReadAgain' => t('import.notReadAgain'),
  'Nothing' => sentences([t('import.nothingTitle'), t('import.nothingText')]),
  'NotSetup' => sentences([t('import.notSetupTitle'), t('import.notSetupText')]),
  'NotPicture' => sentences([t('import.notPictureTitle'), t('import.notPictureText')]),
  'NotLink' => sentences([t('import.notLinkTitle'), t('import.notLinkText')]),
  'NotBackup' => sentences([t('import.notBackupTitle'), t('import.notBackupText')]),
  'Kit' => sentences([t('import.kitTitle'), t('import.kitText')]),
  'Repeated' => sentences([t('import.repeatedTitle'), t('import.repeatedText')]),
  'OtherExport' => sentences([t('import.otherExportTitle'), t('import.otherExportText')]),
  'Newer' => sentences([t('import.newerTitle'), t('import.newerText')]),
  'OnlyForAccount' => sentences([t('import.onlyForAccountTitle'), t('import.onlyForAccountText')]),
  'TooLarge' => sentences([t('import.tooLargeTitle'), t('import.tooLargeText')]),
  'Damaged' => sentences([t('import.damagedTitle'), t('import.damagedText')]),
  'Slow' => sentences([t('import.slowTitle'), t('import.slowText')]),
  _ => t('import.failedTitle'),
};
