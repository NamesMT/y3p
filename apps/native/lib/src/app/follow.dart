import 'dart:async';

import 'package:flutter/widgets.dart';

import '../rust/dart.dart';

/// Calls [read] at the start and after each change in Rust, here or by the host. Never twice at once: then
/// an older answer could come last.
mixin Follow<T extends StatefulWidget> on State<T> {
  StreamSubscription<void>? _changes;
  bool _isReading = false;
  bool _isOld = false;

  Future<void> read();

  @override
  void initState() {
    super.initState();
    unawaited(_follow());
  }

  Future<void> _follow() async {
    final changes = (await watch()).listen((_) => unawaited(refresh()));
    if (!mounted) return changes.cancel();
    _changes = changes;
    // Something can have changed before that.
    await refresh();
  }

  Future<void> refresh() async {
    _isOld = true;
    if (_isReading) return;
    _isReading = true;
    try {
      while (_isOld && mounted) {
        _isOld = false;
        await read();
      }
    } finally {
      _isReading = false;
    }
  }

  @override
  void dispose() {
    unawaited(_changes?.cancel());
    super.dispose();
  }
}
