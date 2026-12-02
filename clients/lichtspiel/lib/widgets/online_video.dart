import 'dart:io';
import 'package:flutter/material.dart';
import 'package:flutter_inappwebview/flutter_inappwebview.dart';
import 'package:url_launcher/url_launcher.dart';
import '../i18n.dart';
import '../theme.dart';

/// An online video of a title (a TMDB entry: key, name, site), played in the app as in the web apps: YouTube's
/// player in a window over the page. Where the app has no web view (Linux) it opens in the browser instead.
Future<void> playOnlineVideo(BuildContext context, Map v) async {
  final key = '${v['key'] ?? ''}';
  if (key.isEmpty) return;
  final watch = Uri.parse('https://www.youtube.com/watch?v=${Uri.encodeComponent(key)}');
  if (!(Platform.isAndroid || Platform.isIOS || Platform.isMacOS || Platform.isWindows)) {
    await launchUrl(watch, mode: LaunchMode.externalApplication);
    return;
  }
  await showDialog<void>(
    context: context,
    builder: (d) => Dialog(
      insetPadding: const EdgeInsets.all(24),
      clipBehavior: Clip.antiAlias,
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 1100),
        child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          Padding(
            padding: const EdgeInsets.fromLTRB(20, 8, 8, 8),
            child: Row(children: [
              Expanded(child: Text('${v['name'] ?? tr('Trailer')}', style: Theme.of(d).textTheme.titleMedium, maxLines: 1, overflow: TextOverflow.ellipsis)),
              IconButton(tooltip: tr('Open in the browser'), icon: const Icon(Icons.open_in_new), onPressed: () => launchUrl(watch, mode: LaunchMode.externalApplication)),
              IconButton(tooltip: tr('Close'), icon: const Icon(Icons.close), onPressed: () => Navigator.pop(d)),
            ]),
          ),
          Flexible(child: AspectRatio(aspectRatio: 16 / 9, child: _YouTube(videoKey: key))),
          Padding(
            padding: const EdgeInsets.fromLTRB(20, 8, 20, 12),
            child: Text(tr('Online video from {site}', {'site': '${v['site'] ?? 'YouTube'}'}), style: TextStyle(fontSize: 12, color: d.faint)),
          ),
        ]),
      ),
    ),
  );
}

class _YouTube extends StatelessWidget {
  final String videoKey;
  const _YouTube({required this.videoKey});

  @override
  Widget build(BuildContext context) {
    final src = 'https://www.youtube-nocookie.com/embed/${Uri.encodeComponent(videoKey)}?autoplay=1&rel=0&playsinline=1';
    // YouTube's embedded player refuses to play without a page around it that has an address (error 153), so
    // the frame sits in a small page given an https address, as in the web apps.
    final page = '''<!DOCTYPE html><html><head><meta name="viewport" content="width=device-width, initial-scale=1">
<style>html,body{margin:0;height:100%;background:#000;overflow:hidden}iframe{border:0;width:100%;height:100%}</style></head>
<body><iframe src="$src" allow="autoplay; encrypted-media; picture-in-picture; fullscreen" allowfullscreen
referrerpolicy="strict-origin-when-cross-origin"></iframe></body></html>''';
    return ColoredBox(
      color: Colors.black,
      child: InAppWebView(
        initialData: InAppWebViewInitialData(data: page, baseUrl: WebUri('https://www.youtube-nocookie.com')),
        initialSettings: InAppWebViewSettings(
          mediaPlaybackRequiresUserGesture: false,
          allowsInlineMediaPlayback: true,
          iframeAllowFullscreen: true,
          transparentBackground: true,
          useShouldOverrideUrlLoading: true,
        ),
        // Links out of the player (the YouTube logo, "Watch on YouTube") open in the browser, not in this frame.
        shouldOverrideUrlLoading: (controller, nav) async {
          final url = nav.request.url;
          if (nav.isForMainFrame && url != null && url.host.isNotEmpty && !url.host.endsWith('youtube-nocookie.com')) {
            launchUrl(url, mode: LaunchMode.externalApplication);
            return NavigationActionPolicy.CANCEL;
          }
          return NavigationActionPolicy.ALLOW;
        },
      ),
    );
  }
}
