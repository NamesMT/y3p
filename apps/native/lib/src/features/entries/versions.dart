import 'package:material_ui/material_ui.dart';

import '../../app/follow.dart';
import '../../rust/dart/entries.dart';
import '../../ui/parts.dart';
import '../../ui/texts.dart';
import 'changed.dart';
import 'secret.dart';

class VersionsPage extends StatefulWidget {
  const VersionsPage({super.key, required this.vault, required this.entry, required this.readOnly});
  final bool readOnly;
  final String vault;
  final Entry entry;
  @override
  State<VersionsPage> createState() => _VersionsPageState();
}

class _VersionsPageState extends State<VersionsPage> with Follow, Try {
  Map<VersionField, List<Version>>? _all;
  Object? _failed;

  @override
  Future<void> read() async {
    try {
      final all = <VersionField, List<Version>>{};
      for (final field in VersionField.values) {
        final list = await versions(vault: widget.vault, entry: widget.entry.id, field: field);
        if (list.isNotEmpty) all[field] = list;
      }
      if (mounted) {
        setState(() {
          _all = all;
          _failed = null;
        });
      }
    } catch (error) {
      if (mounted) setState(() => _failed = error);
    }
  }

  String _label(VersionField field) => switch (field) {
    VersionField.password => t('field.password'),
    VersionField.token => t('field.token'),
    VersionField.otp => t('field.otp'),
    VersionField.notes => t('field.notes'),
    VersionField.recoveryCodes => t('field.siteRecoveryCodes'),
  };

  Future<VersionValue?> _read(VersionField field, Version item) async {
    String? password;
    if (item.locked || widget.entry.isLocked) {
      password = await showDialog<String>(
        context: context,
        useRootNavigator: false,
        builder: (_) => const _AskPassword(),
      );
      if (password == null || !mounted) return null;
    }
    return versionValue(
      vault: widget.vault,
      entry: widget.entry.id,
      field: field,
      version: item.id,
      password: password,
    );
  }

  Future<void> _change(VersionField field, List<Version> list, Version? pick) => attempt(() async {
    final count = list.length - 1;
    if (pick == null) {
      if (!await ask(
        context,
        title: t('versions.clearTitle', {'number': count}),
        text: t('versions.clearAboutUnnamed', {'field': _label(field)}),
        yes: t('versions.clearNow'),
        no: t('common.cancel'),
      )) {
        return;
      }
    } else if (list.length > 10 &&
        !await ask(
          context,
          title: t('versions.loseTitle', {'number': list.length - 10}),
          text: t('versions.lose', {'number': list.length - 10}),
          yes: t('versions.useThis'),
          no: t('common.cancel'),
        )) {
      return;
    }
    if (!mounted) return;
    await changeVersions(
      vault: widget.vault,
      entry: widget.entry.id,
      field: field,
      seen: [for (final item in list) item.id],
      pick: pick?.id,
    );
  });

  Widget _value(VersionValue? value) => Column(
    crossAxisAlignment: CrossAxisAlignment.start,
    children: [
      if (value != null) ...[
        SecretText(value.text.isEmpty ? t('field.empty') : value.text),
        if (value.hash case final hash?)
          Text(
            [
              hashNames[hash]!,
              t('field.digits', {'number': value.digits}),
              t('field.seconds', {'number': value.period}),
            ].join(' · '),
          ),
      ],
    ],
  );

  List<Widget> _group(VersionField field, List<Version> list) {
    final conflict = list.any((item) => item.conflicting);
    return [
      Section(_label(field)),
      if (conflict) Hint(t('versions.conflictAbout')),
      for (final item in list) ...[
        Text(
          [
            momentText(item.dateMs, withSeconds: true),
            if (item.current) t('versions.inUse'),
            if (item.conflicting) t('versions.conflict'),
          ].join(' · '),
        ),
        if (item.unreadable)
          Hint(t('locked.unreadableVersion'))
        else
          SecretView<VersionValue?>(
            key: ValueKey((field, item.id)),
            showLabel: t('entry.showWhat', {'what': _label(field)}),
            hideLabel: t('entry.hideWhat', {'what': _label(field)}),
            read: () => _read(field, item),
            builder: (_, value) => _value(value),
          ),
        if (!widget.readOnly &&
            !widget.entry.isLocked &&
            !item.unreadable &&
            !item.locked &&
            (!item.current || conflict))
          OutlinedButton(
            onPressed: isBusy ? null : () => _change(field, list, item),
            child: Text(item.current ? t('versions.keepNewest') : t('versions.useThis')),
          ),
      ],
      if (!widget.readOnly && !widget.entry.isLocked && !conflict && list.length > 1)
        TextButton(
          onPressed: isBusy ? null : () => _change(field, list, null),
          child: Text(t('versions.clearOf', {'field': _label(field)})),
        ),
    ];
  }

  @override
  Widget build(BuildContext context) => FormPage(
    title: widget.entry.name.isEmpty ? t('versions.titleUnnamed') : t('versions.title', {'name': widget.entry.name}),
    onBack: () => Navigator.pop(context),
    children: [
      if (_failed case final error?) ProblemText(error),
      if (problem case final error?) ProblemText(error),
      if (_all case final all?) ...[
        if (all.values.every((list) => list.length == 1) && !widget.entry.isLocked) Hint(t('versions.none')),
        for (final MapEntry(:key, :value) in all.entries) ..._group(key, value),
      ],
    ],
  );
}

class _AskPassword extends StatefulWidget {
  const _AskPassword();
  @override
  State<_AskPassword> createState() => _AskPasswordState();
}

class _AskPasswordState extends State<_AskPassword> {
  final _password = TextEditingController();
  @override
  void dispose() {
    _password.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => AlertDialog(
    scrollable: true,
    title: Text(t('locked.askUnnamed')),
    content: PasswordField(controller: _password, autofocus: true),
    actions: [
      TextButton(onPressed: () => Navigator.pop(context), child: Text(t('common.cancel'))),
      FilledButton(onPressed: () => Navigator.pop(context, _password.text), child: Text(t('common.unlock'))),
    ],
  );
}
