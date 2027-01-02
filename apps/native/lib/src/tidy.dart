import 'dart:convert';

final _break = RegExp(r'[\r\n]+');
final _columns = RegExp(r'\t+|\s{2,}|\s+(?=\d{1,3}[.)]\s|[•▪◦●☐□])');
final _mark = RegExp(r'^(?:\d{1,3}[.)]\s+|[-*]\s+|[•▪◦●☐□]\s*)');
final _onlyMark = RegExp(r'^(?:\d{1,3}[.)]|[-*•▪◦●☐□])$');

List<String> _lines(String text) => [
  for (final line in text.split(_break))
    if (line.trim() case final code when code.isNotEmpty) code,
];

/// A copied list of recovery codes with one code per line: without bullets and numbers such as `1.`, and with columns
/// below each other. Nothing if it has none of that. By the rules of `locals/ui/src/form/tidy-codes.ts`.
String? tidyCodes(String text) {
  final lines = _lines(text);
  final codes = [
    for (final line in lines)
      for (final part in line.split(_columns))
        if (part.replaceFirst(_mark, '').trim() case final code when code.isNotEmpty && !_onlyMark.hasMatch(code)) code,
  ].join('\n');
  return codes.isEmpty || codes == lines.join('\n') ? null : codes;
}

/// What the vault takes, in bytes
bool fits(String text) {
  final lines = _lines(text);
  return lines.length <= 100 && lines.every((line) => utf8.encode(line).length <= 256);
}
