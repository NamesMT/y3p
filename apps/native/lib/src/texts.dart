import 'dart:convert';

import 'package:flutter/services.dart' show rootBundle;
import 'package:intl/intl.dart';
import 'package:material_ui/material_ui.dart';

/// All languages of y3p: `locals/locales`, where every word of it is. `scripts/texts.mjs` brings them here.
const languages = {
  'en': 'English',
  'de': 'Deutsch',
  'es': 'Español',
  'fr': 'Français',
  'ja': '日本語',
  'ko': '한국어',
  'pt-BR': 'Português (Brasil)',
  'ru': 'Русский',
  'vi': 'Tiếng Việt',
  'zh-CN': '简体中文',
};

/// The first of these that y3p has.
String languageFor(List<Locale> wanted) {
  for (final Locale(:languageCode, :scriptCode, :countryCode) in wanted) {
    if (languageCode == 'pt') return 'pt-BR';
    if (languageCode == 'zh') {
      // Whoever reads traditional characters gets the next language of the list.
      if (scriptCode == 'Hant' || (scriptCode == null && const ['TW', 'HK', 'MO'].contains(countryCode))) continue;
      return 'zh-CN';
    }
    if (languages.containsKey(languageCode)) return languageCode;
  }
  return 'en';
}

String _language = 'en';
Map<String, dynamic> _texts = const {};
final _parsed = <String, List<_Part>>{};

/// That of now, such as `pt-BR`.
String get language => _language;

Locale get locale => switch (_language.split('-')) {
  [final language, final country] => Locale(language, country),
  // English has the dates of Britain, as its words are.
  ['en'] => const Locale('en', 'GB'),
  _ => Locale(_language),
};

/// For `intl`
String get _intl => locale.toString();

/// From then on, [t] gives this language. Whoever calls it draws everything again.
Future<void> useLanguage(String language) async {
  final texts = jsonDecode(await rootBundle.loadString('assets/texts/$language.json', cache: false));
  _texts = texts as Map<String, dynamic>;
  _language = language;
  _parsed.clear();
}

/// For tests, which have no assets.
@visibleForTesting
void useTexts(String language, Map<String, dynamic> texts) {
  _texts = texts;
  _language = language;
  _parsed.clear();
}

/// The text with this key, and with its values. Write the key as a whole: `scripts/texts.mjs` looks for it.
String t(String key, [Map<String, Object?> values = const {}]) => _plain(_partsOf(key), values);

/// A text in which parts look different, such as `<b>` for bold. [tags] draws the others.
class Rich extends StatelessWidget {
  const Rich(this.textKey, this.values, {super.key, this.tags = const {}, this.style});

  final String textKey;
  final Map<String, Object?> values;
  final Map<String, InlineSpan Function(String text)> tags;
  final TextStyle? style;

  @override
  Widget build(BuildContext context) {
    InlineSpan draw(_Part part) => switch (part) {
      _Tag(:final name, :final parts) =>
        tags[name]?.call(_plain(parts, values)) ??
            TextSpan(
              text: _plain(parts, values),
              style: const TextStyle(fontWeight: FontWeight.w600),
            ),
      _ => TextSpan(text: _plain([part], values)),
    };
    return Text.rich(TextSpan(children: [for (final part in _partsOf(textKey)) draw(part)]), style: style);
  }
}

List<_Part> _partsOf(String key) => _parsed[key] ??= _Reader(_texts[key] as String? ?? key).read();

String _plain(List<_Part> parts, Map<String, Object?> values) {
  String fill(_Part part) {
    switch (part) {
      case _Words(:final text):
        return text;
      case _Tag(:final parts):
        return _plain(parts, values);
      case _Value(:final name):
        final value = values[name];
        return value is num ? NumberFormat.decimalPattern(_intl).format(value) : '${value ?? ''}';
      case _Choice(:final name, :final isPlural, :final forms):
        final value = values[name];
        final form = isPlural ? forms['=$value'] ?? forms[pluralOf(_language, value! as num)] : forms['$value'];
        return _plain(form ?? forms['other']!, values);
    }
  }

  return parts.map(fill).join();
}

/// The form for a whole number, by the rules of Unicode.
String pluralOf(String language, num number) {
  final n = number.toInt();
  switch (language) {
    case 'ja' || 'ko' || 'vi' || 'zh-CN':
      return 'other';
    case 'fr' || 'pt-BR':
      return n < 2 ? 'one' : 'other';
    case 'ru':
      final (ten, hundred) = (n % 10, n % 100);
      if (ten == 1 && hundred != 11) return 'one';
      return ten >= 2 && ten <= 4 && (hundred < 12 || hundred > 14) ? 'few' : 'many';
    default:
      return n == 1 ? 'one' : 'other';
  }
}

sealed class _Part {
  const _Part();
}

class _Words extends _Part {
  const _Words(this.text);
  final String text;
}

class _Value extends _Part {
  const _Value(this.name);
  final String name;
}

class _Choice extends _Part {
  const _Choice(this.name, this.isPlural, this.forms);
  final String name;
  final bool isPlural;
  final Map<String, List<_Part>> forms;
}

class _Tag extends _Part {
  const _Tag(this.name, this.parts);
  final String name;
  final List<_Part> parts;
}

/// The small part of ICU messages that the sheets use, as in `locals/locales/src/message.ts`. Their tests read every
/// text, so this one takes them for right.
class _Reader {
  _Reader(this._text);

  static final _name = RegExp('[a-zA-Z][a-zA-Z0-9]*');
  static final _form = RegExp('[^ {}]+');
  final String _text;
  int _at = 0;

  List<_Part> read() => _parts('', null);

  bool _take(String what) {
    final isHere = _text.startsWith(what, _at);
    if (isHere) _at += what.length;
    return isHere;
  }

  String _find(RegExp what) {
    final found = what.matchAsPrefix(_text, _at)!.group(0)!;
    _at += found.length;
    return found;
  }

  void _space() {
    while (_take(' ') || _take('\n')) {}
  }

  _Part _argument() {
    final name = _find(_name);
    if (_take('}')) return _Value(name);
    _take(', ');
    final isPlural = _find(_name) == 'plural';
    _take(',');
    final forms = <String, List<_Part>>{};
    for (_space(); !_take('}'); _space()) {
      final form = _find(_form);
      _space();
      _take('{');
      forms[form] = _parts('}', isPlural ? name : null);
      _take('}');
    }
    return _Choice(name, isPlural, forms);
  }

  List<_Part> _parts(String end, String? counted) {
    final found = <_Part>[];
    final words = StringBuffer();
    void add(_Part part) {
      if (words.isNotEmpty) found.add(_Words(words.toString()));
      words.clear();
      found.add(part);
    }

    while (_at < _text.length && (end.isEmpty || !_text.startsWith(end, _at))) {
      if (_take('{')) {
        add(_argument());
      } else if (counted != null && _take('#')) {
        add(_Value(counted));
      } else if (_take('<')) {
        final name = _find(_name);
        _take('>');
        final parts = _parts('</$name>', counted);
        _take('</$name>');
        add(_Tag(name, parts));
      } else {
        words.write(_text[_at++]);
      }
    }
    if (words.isNotEmpty) found.add(_Words(words.toString()));
    return found;
  }
}

/// Whole sentences in one line.
String sentences(Iterable<String?> all) =>
    all.nonNulls.where((text) => text.isNotEmpty).join(const ['ja', 'zh-CN'].contains(_language) ? '' : ' ');

/// Items separated for reading in one line.
String listText(Iterable<String> items) => items.join(const ['ja', 'zh-CN'].contains(_language) ? '、' : ', ');

/// The date here, such as "26 November". With the year if it is not this one, or always for paper.
String dateText(int ms, {bool withYear = false}) {
  final date = DateTime.fromMillisecondsSinceEpoch(ms);
  final form = !withYear && date.year == DateTime.now().year ? DateFormat.MMMMd(_intl) : DateFormat.yMMMMd(_intl);
  return form.format(date);
}

/// "25 December, 14:05": there can be several on one day.
String momentText(int ms, {bool withSeconds = false}) {
  final date = DateTime.fromMillisecondsSinceEpoch(ms);
  return '${dateText(ms)}, ${(withSeconds ? DateFormat.Hms(_intl) : DateFormat.Hm(_intl)).format(date)}';
}

/// A day that is counted since 1970, the same in every time zone.
String dayText(int days) => DateFormat.yMMMMd(_intl).format(dateOfDay(days));

DateTime dateOfDay(int days) => DateTime.fromMillisecondsSinceEpoch(days * Duration.millisecondsPerDay, isUtc: true);

/// A foreign text inside of ours. Without the marks, one that is written from right to left could turn ours around.
String isolated(String text) => '\u2068$text\u2069';
