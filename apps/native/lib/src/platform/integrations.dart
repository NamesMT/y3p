import 'channel.dart';

/// What the user has chosen, for the parts in the host. Nothing: that of the phone.
Future<void> keepLanguage(String? language) => channel.invokeMethod('language', language);

Future<void> allowScreenshots(bool allow) => channel.invokeMethod('screenshots', allow);
