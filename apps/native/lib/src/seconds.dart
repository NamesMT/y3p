import 'dart:async';

import 'package:flutter/widgets.dart';

/// Tells its listeners when a second of the clock begins. It rests while nobody listens or sees it.
final seconds = _Seconds();

class _Seconds extends ChangeNotifier {
  Timer? _timer;
  late final _life = AppLifecycleListener(onShow: _restart, onHide: _stop);

  @override
  void addListener(VoidCallback listener) {
    super.addListener(listener);
    _life;
    if (_timer == null) _plan();
  }

  @override
  void removeListener(VoidCallback listener) {
    super.removeListener(listener);
    if (!hasListeners) _stop();
  }

  void _plan() {
    final after = DateTime.now().millisecond;
    _timer = Timer(Duration(milliseconds: 1000 - after), () {
      _timer = null;
      if (!hasListeners) return;
      _plan();
      notifyListeners();
    });
  }

  void _restart() {
    _stop();
    if (!hasListeners) return;
    _plan();
    notifyListeners();
  }

  void _stop() {
    _timer?.cancel();
    _timer = null;
  }
}
