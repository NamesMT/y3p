import 'package:flutter/foundation.dart';

import '../ui/texts.dart';

/// These instructions describe the host OS. Feature availability comes from the host's capabilities.
bool get _android => defaultTargetPlatform == TargetPlatform.android;

String? get biometricSetupHint => _android ? t('native.fingerNone') : null;
String? get screenshotHint => _android ? t('native.screenshotsAbout') : null;
String? get clipboardHint => _android ? t('native.clearLimits') : null;
