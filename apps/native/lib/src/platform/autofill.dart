import 'package:material_ui/material_ui.dart';

import '../ui/parts.dart';
import '../ui/texts.dart';
import 'channel.dart';
import 'host.dart';

Widget? autofillPage(Capabilities capabilities) => capabilities.androidAutofill ? const _AndroidAutofillPage() : null;

class _AndroidAutofillPage extends StatefulWidget {
  const _AndroidAutofillPage();

  @override
  State<_AndroidAutofillPage> createState() => _AndroidAutofillPageState();
}

class _AndroidAutofillPageState extends State<_AndroidAutofillPage> {
  bool _noSettings = false;

  Future<void> _open() async {
    final ok = await channel.invokeMethod<bool>('openAutofillSettings') ?? false;
    if (!ok && mounted) setState(() => _noSettings = true);
  }

  @override
  Widget build(BuildContext context) => FormPage(
    title: t('native.autofillTitle'),
    onBack: () => Navigator.of(context).pop(),
    children: [
      Text(t('native.autofillAbout')),
      FilledButton(onPressed: _open, child: Text(t('native.autofillOpen'))),
      if (_noSettings) Hint(t('native.autofillNoSettings')),
      Hint(t('native.autofillChrome')),
    ],
  );
}
