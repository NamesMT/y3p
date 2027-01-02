import 'dart:typed_data';

import 'channel.dart';

/// The file that the user chooses, or nothing.
Future<Uint8List?> openFile() => channel.invokeMethod<Uint8List>('open');

/// The user chooses where a new file goes. Gives its place for [writeFile], or nothing.
Future<String?> createFile(String name) => channel.invokeMethod<String>('create', name);

/// Gives what can be read there afterwards.
Future<Uint8List> writeFile(String place, Uint8List bytes) async =>
    (await channel.invokeMethod<Uint8List>('write', {'file': place, 'bytes': bytes}))!;

/// The host asks for the printer. The kit goes nowhere else.
Future<void> printKit({
  required String title,
  required List<String> texts,
  required String code,
  required Uint8List squares,
  required int size,
}) => channel.invokeMethod('print', {'title': title, 'texts': texts, 'code': code, 'squares': squares, 'size': size});

/// Only the isolated reader decodes the selected document.
Future<String?> pickDocument() => channel.invokeMethod<String>('pick');

Future<String?> readSource(
  int token,
  String source, {
  String? file,
  String? links,
  String? password,
  bool again = false,
}) => channel.invokeMethod<String>('read', {
  'token': token,
  'source': source,
  'file': file,
  'links': links,
  'password': password,
  'again': again,
});

Future<void> stopReading(int token) => channel.invokeMethod<void>('stop', token);

Future<void> writePlain(int token, String file) =>
    channel.invokeMethod<Uint8List>('plain', {'token': token, 'file': file});
