import 'package:flutter/services.dart';

const _system = MethodChannel('app.y3p/system');

/// The file that the user chooses, or nothing.
Future<Uint8List?> openFile() => _system.invokeMethod<Uint8List>('open');

/// The user chooses where a new file goes. Gives its place for [writeFile], or nothing.
Future<String?> createFile(String name) => _system.invokeMethod<String>('create', name);

/// Gives what can be read there afterwards.
Future<Uint8List> writeFile(String place, Uint8List bytes) async =>
    (await _system.invokeMethod<Uint8List>('write', {'file': place, 'bytes': bytes}))!;

enum Secret { code, password, token }

/// Never comes through here as text.
Future<void> copySecret(String vault, String entry, Secret what) =>
    _system.invokeMethod('copy', {'vault': vault, 'entry': entry, 'what': what.name.toUpperCase()});
