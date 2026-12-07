import 'dart:convert';
import 'dart:io';
import 'package:flutter/foundation.dart';
import 'package:material_ui/material_ui.dart';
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

  /// Where the player's page is given on Windows; never fetched from the network.
  static const _pageUrl = 'https://www.youtube-nocookie.com/lichtspiel-player.html';

  @override
  Widget build(BuildContext context) {
    final src = 'https://www.youtube-nocookie.com/embed/${Uri.encodeComponent(videoKey)}?autoplay=1&rel=0&playsinline=1';
    // YouTube's embedded player refuses to play without a page around it that has an address (error 153, "Fehler
    // bei der Konfiguration des Videoplayers"), so the frame sits in a small page given an https address, as in
    // the web apps.
    final page = '''<!DOCTYPE html><html><head><meta name="viewport" content="width=device-width, initial-scale=1">
<style>html,body{margin:0;height:100%;background:#000;overflow:hidden}iframe{border:0;width:100%;height:100%}</style></head>
<body><iframe src="$src" allow="autoplay; encrypted-media; picture-in-picture; fullscreen" allowfullscreen
referrerpolicy="strict-origin-when-cross-origin"></iframe></body></html>''';
    // On Windows the web view drops the address given with a page's text (WebView2 shows it as about:blank), so
    // there the page is asked for at that address and handed over when the web view requests it.
    final served = Platform.isWindows;
    return ColoredBox(
      color: Colors.black,
      child: InAppWebView(
        initialData: served ? null : InAppWebViewInitialData(data: page, baseUrl: WebUri('https://www.youtube-nocookie.com')),
        initialUrlRequest: served ? URLRequest(url: WebUri(_pageUrl)) : null,
        initialSettings: InAppWebViewSettings(
          mediaPlaybackRequiresUserGesture: false,
          allowsInlineMediaPlayback: true,
          iframeAllowFullscreen: true,
          transparentBackground: true,
          useShouldOverrideUrlLoading: true,
          useShouldInterceptRequest: served,
        ),
        shouldInterceptRequest: served
            ? (controller, req) async => req.url.toString() == _pageUrl
                ? WebResourceResponse(contentType: 'text/html; charset=utf-8', contentEncoding: '', statusCode: 200, reasonPhrase: 'OK', data: Uint8List.fromList(utf8.encode(page)))
                : null
            : null,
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
