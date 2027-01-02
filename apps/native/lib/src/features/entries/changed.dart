import 'package:material_ui/material_ui.dart' hide FormField;

import '../../rust/dart/entries.dart';
import '../../ui/look.dart';
import '../../ui/parts.dart';
import '../../ui/texts.dart';
import '../../ui/tile.dart';
import 'secret.dart';

String nameOfSecret(Kind kind) => switch (kind) {
  Kind.password => t('field.password'),
  Kind.token => t('field.token'),
  _ => t('field.otp'),
};

const hashNames = {Hash.sha1: 'SHA-1', Hash.sha256: 'SHA-256', Hash.sha512: 'SHA-512'};

/// A website as people read it. Any other scheme stays.
String websiteText(Website website) {
  final address = website.address.replaceFirst(RegExp('^https://'), '');
  return website.subdomains ? t('field.withSubdomains', {'website': isolated(address)}) : address;
}

/// Fields of a form that somebody also changed elsewhere. The user picks one value for each: nothing is chosen at
/// first. Gives the fields in which the saved value stays, and nothing if the user goes back to the form.
class ChangedElsewhere extends StatefulWidget {
  const ChangedElsewhere({
    super.key,
    required this.vault,
    required this.form,
    required this.theirs,
    required this.fields,
  });

  final String vault;

  /// What the user wants to save
  final EntryForm form;
  final EntryValues theirs;
  final List<FormField> fields;

  @override
  State<ChangedElsewhere> createState() => _ChangedElsewhereState();
}

class _ChangedElsewhereState extends State<ChangedElsewhere> {
  final _isMine = <FormField, bool>{};

  String _nameOf(FormField field) => switch (field) {
    FormField.name => t('field.name'),
    FormField.account => widget.form.kind == Kind.token ? t('field.usedFor') : t('field.account'),
    FormField.secret => nameOfSecret(widget.form.kind),
    FormField.hash => t('field.algorithm'),
    FormField.digits => t('field.digitsOfCode'),
    FormField.period => t('field.period'),
    FormField.websites => t('field.websites'),
    FormField.expiresOn => t('field.expiryDate'),
    FormField.icon => t('field.icon'),
    FormField.hue => t('field.colour'),
    FormField.notes => t('field.notes'),
    FormField.recoveryCodes => t('field.siteRecoveryCodes'),
  };

  /// In words. Not of a secret
  String _textOf(FormField field, EntryValues values) {
    final text = switch (field) {
      FormField.name => values.name,
      FormField.account => values.account,
      FormField.hash => hashNames[values.hash]!,
      FormField.digits => t('field.digits', {'number': values.digits}),
      FormField.period => t('field.seconds', {'number': values.period}),
      FormField.websites => values.websites.isEmpty ? t('field.none') : values.websites.map(websiteText).join('\n'),
      FormField.expiresOn => switch (values.expiresOn) {
        final day? => dayText(day),
        null => t('field.noDate'),
      },
      FormField.icon => switch (values.icon) {
        final icon? => iconName(icon),
        null => t('field.firstLetter'),
      },
      FormField.hue => hueName(values.hue),
      FormField.secret || FormField.notes || FormField.recoveryCodes => '',
    };
    return text.isEmpty ? t('field.empty') : text;
  }

  Future<String> _secretOf(FormField field, bool isMine) async {
    final EntryForm(:entry, :values) = widget.form;
    if (!isMine) return entrySecret(vault: widget.vault, entry: entry!, what: field);
    return switch (field) {
          FormField.secret => values.secret,
          FormField.notes => values.notes,
          _ => values.recoveryCodes,
        } ??
        '';
  }

  Widget _value(FormField field, bool isMine) {
    final values = isMine ? widget.form.values : widget.theirs;
    switch (field) {
      case FormField.secret || FormField.notes || FormField.recoveryCodes:
        final name = _nameOf(field);
        final what = isMine ? t('form.mineOf', {'field': name}) : t('form.theirsOf', {'field': name});
        return SecretView<String>(
          showLabel: t('entry.showWhat', {'what': what}),
          hideLabel: t('entry.hideWhat', {'what': what}),
          read: () => _secretOf(field, isMine),
          builder: (_, text) => SecretText(text.isEmpty ? t('field.empty') : text),
        );
      case FormField.icon || FormField.hue:
        return Row(
          spacing: 12,
          children: [
            EntryTile(name: values.name, icon: values.icon, hue: values.hue),
            Expanded(child: Text(_textOf(field, values))),
          ],
        );
      default:
        return Text(_textOf(field, values));
    }
  }

  @override
  Widget build(BuildContext context) {
    final colours = Theme.of(context).colorScheme;
    final name = widget.theirs.name;
    const withVersions = [
      FormField.secret,
      FormField.hash,
      FormField.digits,
      FormField.period,
      FormField.notes,
      FormField.recoveryCodes,
    ];
    return FormPage(
      title: name.isEmpty ? t('form.changedTitleUnnamed') : t('form.changedTitle', {'name': isolated(name)}),
      onBack: () => Navigator.of(context).pop(),
      bottom: FilledButton(
        onPressed: _isMine.length < widget.fields.length
            ? null
            : () => Navigator.of(context).pop({
                for (final MapEntry(key: field, value: isMine) in _isMine.entries)
                  if (!isMine) field,
              }),
        child: Text(t('common.save')),
      ),
      children: [
        for (final field in widget.fields) ...[
          Section(_nameOf(field)),
          RadioGroup<bool>(
            groupValue: _isMine[field],
            onChanged: (isMine) => setState(() => _isMine[field] = isMine!),
            child: Column(
              spacing: 8,
              children: [
                for (final isMine in const [true, false])
                  Material(
                    color: colours.surface,
                    clipBehavior: Clip.antiAlias,
                    shape: RoundedRectangleBorder(
                      borderRadius: BorderRadius.circular(Shapes.of(context).corner),
                      side: BorderSide(color: _isMine[field] == isMine ? colours.onSurface : colours.outlineVariant),
                    ),
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      children: [
                        RadioListTile(value: isMine, title: Text(isMine ? t('form.mine') : t('form.theirs'))),
                        Padding(padding: const EdgeInsets.fromLTRB(16, 0, 16, 12), child: _value(field, isMine)),
                      ],
                    ),
                  ),
              ],
            ),
          ),
        ],
        if (!widget.fields.every(withVersions.contains)) Hint(t('form.valueLost')),
      ],
    );
  }
}

EntryForm resolve(EntryForm form, EntryValues theirs, Set<FormField> useSaved) {
  final mine = form.values;
  final saved = useSaved.contains;
  return EntryForm(
    kind: form.kind,
    entry: form.entry,
    start: form.start,
    values: EntryValues(
      name: saved(FormField.name) ? theirs.name : mine.name,
      account: saved(FormField.account) ? theirs.account : mine.account,
      secret: saved(FormField.secret) ? null : mine.secret,
      notes: saved(FormField.notes) ? null : mine.notes,
      recoveryCodes: saved(FormField.recoveryCodes) ? null : mine.recoveryCodes,
      hash: saved(FormField.hash) ? theirs.hash : mine.hash,
      digits: saved(FormField.digits) ? theirs.digits : mine.digits,
      period: saved(FormField.period) ? theirs.period : mine.period,
      websites: saved(FormField.websites) ? theirs.websites : mine.websites,
      expiresOn: saved(FormField.expiresOn) ? theirs.expiresOn : mine.expiresOn,
      icon: saved(FormField.icon) ? theirs.icon : mine.icon,
      hue: saved(FormField.hue) ? theirs.hue : mine.hue,
    ),
  );
}
