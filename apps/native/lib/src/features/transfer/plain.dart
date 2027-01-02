import 'dart:async';

import 'package:material_ui/material_ui.dart';

import '../../platform/files.dart';
import '../../rust/dart/transfer.dart';
import '../../ui/parts.dart';
import '../../ui/texts.dart';

/// Rust keeps the file until the host writes it, the vault locks or this page closes.
class PlainPage extends StatefulWidget {
  const PlainPage({super.key, required this.vault});
  final String vault;

  @override
  State<PlainPage> createState() => _PlainPageState();
}

class _PlainPageState extends State<PlainPage> with Try {
  final _password = TextEditingController();
  ExportKind _kind = ExportKind.json;
  int? _token;
  ExportSummary? _summary;
  String? _saved;
  bool _writing = false;

  void _reset() {
    if (_token case final token?) unawaited(endTransfer(token: token));
    _token = null;
    _summary = null;
    problem = null;
  }

  @override
  void dispose() {
    _reset();
    _password.dispose();
    super.dispose();
  }

  void _prepare() => attempt(() async {
    _writing = false;
    _reset();
    final token = await beginTransfer(vault: widget.vault, authenticator: false);
    if (!mounted) return endTransfer(token: token);
    _token = token;
    final password = _password.text;
    _password.clear();
    final summary = await prepareExport(token: token, password: password, kind: _kind);
    if (mounted) setState(() => _summary = summary);
  });

  void _write() => attempt(() async {
    final extension = _kind == ExportKind.links ? 'txt' : _kind.name;
    final name = 'y3p-${DateTime.now().millisecondsSinceEpoch}.$extension';
    final file = await createFile(name);
    if (file == null || !mounted) return;
    _writing = true;
    try {
      await writePlain(_token!, file);
      _saved = name;
    } finally {
      _reset();
    }
  });

  List<Widget> _review(ExportSummary s) {
    final count = switch (_kind) {
      ExportKind.json => s.entries + s.trash,
      ExportKind.csv => s.passwords,
      ExportKind.links => s.codes,
    };
    String label(String name) => name.isEmpty ? t('plainExport.unnamed') : isolated(name);
    return [
      if (s.unknown || s.missing.isNotEmpty) ...[
        Warning(title: t('plainExport.missing'), text: t('plainExport.missingAbout')),
        for (final name in s.missing) Text(label(name)),
      ],
      if (s.unreadablePasskeys.isNotEmpty) ...[
        Warning(title: t('plainExport.unreadablePasskeys')),
        for (final name in s.unreadablePasskeys) Text(label(name)),
      ],
      if (count == 0)
        Text(t('plainExport.nothing'))
      else ...[
        Text(switch (_kind) {
          ExportKind.json when s.trash > 0 => t('plainExport.allWithTrash', {'number': s.entries, 'trash': s.trash}),
          ExportKind.json => t('plainExport.all', {'number': count}),
          ExportKind.csv => sentences([
            t('plainExport.passwords', {'number': count}),
            t('plainExport.passwordsLack'),
          ]),
          ExportKind.links => sentences([
            t('plainExport.links', {'number': count}),
            t('plainExport.linksLack'),
          ]),
        }),
        if (s.omittedPasskeys > 0) Text(t('plainExport.withoutPasskeys', {'number': s.omittedPasskeys})),
        if (s.omittedRecoveryCodes > 0) Text(t('plainExport.withoutRecoveryCodes', {'number': s.omittedRecoveryCodes})),
        if (s.locked > 0) Text(t('locked.inExport', {'number': s.locked})),
        Warning(title: t('plainExport.anybody'), text: t('plainExport.anybodyAbout')),
        BusyButton(text: t('plainExport.save'), isBusy: isBusy, onPressed: _write),
      ],
    ];
  }

  @override
  Widget build(BuildContext context) => FormPage(
    title: t('plainExport.title'),
    onBack: isBusy
        ? null
        : () {
            if (_summary == null) return Navigator.of(context).pop();
            setState(_reset);
          },
    children: [
      if (_saved case final name?) ...[
        Text(t('plainExport.savedAbout', {'file': name})),
        Warning(title: t('plainExport.delete'), text: t('plainExport.deleteAbout')),
        TextButton(onPressed: () => Navigator.of(context).pop(), child: Text(t('common.done'))),
      ] else if (_summary case final summary?)
        ..._review(summary)
      else ...[
        Warning(title: t('plainExport.warning'), text: t('plainExport.warningAbout')),
        Text(t('plainExport.noBackup')),
        Choose(
          label: t('plainExport.what'),
          value: _kind,
          all: {
            ExportKind.json: t('plainExport.json'),
            ExportKind.csv: t('plainExport.csv'),
            ExportKind.links: t('plainExport.asLinks'),
          },
          onChanged: (kind) {
            if (!isBusy) setState(() => _kind = kind);
          },
        ),
        PasswordField(controller: _password, hint: t('plainExport.passwordHint'), onSubmitted: _prepare),
        BusyButton(text: t('common.continue'), isBusy: isBusy, onPressed: _prepare),
      ],
      if (problem case final error?)
        if (_writing) ProblemText.text(t('plainExport.notChecked')) else ProblemText(error),
    ],
  );
}
