import 'package:material_ui/material_ui.dart';
import 'package:flutter/services.dart';
import 'package:share_plus/share_plus.dart';

import 'ui/error_toast.dart';

/// A message at the bottom of the screen, like `Notice` in the terminal's footer. An [error]
/// can be closed, and otherwise goes after [errorShownFor], as a form's [ErrorToast] does;
/// information goes sooner. Switching tabs clears either (`router.dart`).
void notify(BuildContext context, String message, {bool error = false}) {
  final scheme = Theme.of(context).colorScheme;
  ScaffoldMessenger.of(context)
    ..hideCurrentSnackBar()
    ..showSnackBar(
      SnackBar(
        content: Text(
          message,
          style: error ? TextStyle(color: scheme.onErrorContainer) : null,
        ),
        backgroundColor: error ? scheme.errorContainer : null,
        showCloseIcon: error,
        closeIconColor: error ? scheme.onErrorContainer : null,
        duration: error ? errorShownFor : const Duration(seconds: 4),
      ),
    );
}

/// Ask a yes/no question; `true` only on [yes]
Future<bool> confirm(
  BuildContext context, {
  required String title,
  required List<String> lines,
  required String yes,
}) async {
  final answer = await showDialog<bool>(
    context: context,
    builder: (context) => AlertDialog(
      title: Text(title),
      content: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          for (final line in lines)
            Padding(
              padding: const EdgeInsets.only(bottom: 8),
              child: Text(line),
            ),
        ],
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(false),
          child: const Text('Cancel'),
        ),
        FilledButton(
          onPressed: () => Navigator.of(context).pop(true),
          child: Text(yes),
        ),
      ],
    ),
  );
  return answer ?? false;
}

/// Quick Look on iOS (ios/Runner/Viewer.swift), the PDF app on Android (MainActivity.kt)
const _viewer = MethodChannel('compter/viewer');

/// Open a PDF Rust just wrote in the phone's viewer
Future<void> openPdf(BuildContext context, String path) async {
  try {
    await _viewer.invokeMethod<void>('open', path);
  } on PlatformException catch (error) {
    if (context.mounted) {
      notify(context, error.message ?? 'Could not open the PDF', error: true);
    }
  }
}

/// Send a PDF Rust just wrote to another app (mail, WhatsApp, Files)
Future<void> sharePdf(BuildContext context, String path) =>
    shareFile(context, path, 'application/pdf');

/// Send a file Rust just wrote (a PDF, a return's JSON) to another app
Future<void> shareFile(BuildContext context, String path, String mimeType) =>
    shareFiles(context, [(path, mimeType)]);

/// Send files Rust just wrote, as (path, MIME type), to another app in one go
Future<void> shareFiles(
  BuildContext context,
  List<(String, String)> files,
) async {
  final box = context.findRenderObject() as RenderBox?;
  await SharePlus.instance.share(
    ShareParams(
      files: [for (final (path, type) in files) XFile(path, mimeType: type)],
      // iPad shows the share sheet as a popover pointing at what was tapped
      sharePositionOrigin: box == null
          ? null
          : box.localToGlobal(Offset.zero) & box.size,
    ),
  );
}

/// `true` to keep this phone's data, `false` to take the computer's, `null` to decide later
Future<bool?> askWhichToKeep(BuildContext context, String message) {
  return showDialog<bool>(
    context: context,
    builder: (context) => AlertDialog(
      title: const Text('Which data to keep?'),
      content: Text(
        '$message\n\nInvoice numbers can’t be merged, so one side wins. '
        "Taking the computer's keeps this phone's database as a backup.",
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.pop(context),
          child: const Text('Later'),
        ),
        FilledButton.tonal(
          onPressed: () => Navigator.pop(context, false),
          child: const Text("Take computer's"),
        ),
        FilledButton(
          onPressed: () => Navigator.pop(context, true),
          child: const Text("Keep this phone's"),
        ),
      ],
    ),
  );
}
