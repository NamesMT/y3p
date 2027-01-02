import 'channel.dart';

enum Secret { code, password, token, notes }

/// Never comes through here as text.
Future<void> copySecret(String vault, String entry, Secret what) =>
    channel.invokeMethod('copy', {'vault': vault, 'entry': entry, 'what': what.name.toUpperCase()});

Future<void> copyRecoveryCode(String vault, String entry, String code) =>
    channel.invokeMethod('copyRecoveryCode', {'vault': vault, 'entry': entry, 'code': code});

/// The password in a form that is not saved.
Future<void> copyFromDraft(String vault, String draft) =>
    channel.invokeMethod('copyFromDraft', {'vault': vault, 'draft': draft});

/// Copies sensitive text (such as a pairing or update code) through the host's auto-clearing clipboard.
Future<void> copySensitiveText(String text) => channel.invokeMethod('copyText', text);
