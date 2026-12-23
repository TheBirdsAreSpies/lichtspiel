import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:qr_flutter/qr_flutter.dart';
import '../api.dart';
import '../i18n.dart';
import '../theme.dart';
import 'states.dart' show errorText;

/// Whether this person may make guest links (an admin, where switched on): `guest_links` from /api/me.
class GuestLinks {
  static bool allowed = false;

  /// May ask guests into a "Watch together" room: `guest_rooms`.
  static bool rooms = false;
}

/// "Guest link…", as in the web app: a link to one movie or episode for someone without an account, with how
/// long it works, how often it may be started and who it is for; below it, the links there are, to copy or end.
Future<void> guestLinkDialog(BuildContext context, Api api, Map item) =>
    showDialog<void>(context: context, builder: (_) => _GuestLinkDialog(api: api, item: item));

class _GuestLinkDialog extends StatefulWidget {
  final Api api;
  final Map item;
  const _GuestLinkDialog({required this.api, required this.item});
  @override
  State<_GuestLinkDialog> createState() => _GuestLinkDialogState();
}

class _GuestLinkDialogState extends State<_GuestLinkDialog> {
  int days = 3, plays = 1;
  final note = TextEditingController();
  Map? made;
  List<Map> shares = const [];
  bool publicUrl = true, busy = false;

  @override
  void initState() {
    super.initState();
    load();
  }

  @override
  void dispose() {
    note.dispose();
    super.dispose();
  }

  void tell(Object e) => ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(e is String ? e : errorText(e))));

  Future<void> load() async {
    try {
      final r = await widget.api.get('/api/shares') as Map;
      if (!mounted) return;
      setState(() {
        shares = [for (final s in (r['shares'] as List? ?? const [])) s as Map];
        publicUrl = r['publicUrl'] == true;
      });
    } catch (e) {
      if (mounted) tell(e);
    }
  }

  Future<void> make() async {
    setState(() => busy = true);
    try {
      final r = await widget.api.post('/api/shares', {'item': widget.item['id'] ?? widget.item['ratingKey'], 'days': days, 'plays': plays, 'note': note.text.trim()});
      if (!mounted) return;
      setState(() => made = r as Map);
      await load();
    } catch (e) {
      if (mounted) tell(e);
    }
    if (mounted) setState(() => busy = false);
  }

  Future<void> copy(Map s) async {
    await Clipboard.setData(ClipboardData(text: '${s['link']}'));
    if (mounted) tell(tr('Link copied'));
  }

  Future<void> end(Map s) async {
    try {
      await widget.api.delete('/api/shares/${s['code']}');
      if (!mounted) return;
      if (made?['code'] == s['code']) setState(() => made = null);
      await load();
    } catch (e) {
      if (mounted) tell(e);
    }
  }

  String date(Object? sec) {
    final at = DateTime.fromMillisecondsSinceEpoch(((sec ?? 0) as num).toInt() * 1000);
    final l = MaterialLocalizations.of(context);
    return '${l.formatShortDate(at)}, ${l.formatTimeOfDay(TimeOfDay.fromDateTime(at), alwaysUse24HourFormat: MediaQuery.alwaysUse24HourFormatOf(context))}';
  }

  String name(Map s) => '${s['title']}${s['episode'] != null ? ' S${s['season'] ?? 0} · E${s['episode']}' : ''}';
  String used(Map s) => (s['maxPlays'] ?? 0) == 0
      ? tr('started {n} times', {'n': s['plays']})
      : tr('started {n} of {max} times', {'n': s['plays'], 'max': s['maxPlays']});

  @override
  Widget build(BuildContext context) {
    final faint = TextStyle(color: context.faint, fontSize: 13);
    final m = made;
    return AlertDialog(
      title: Text(tr('Guest link for “{title}”', {'title': widget.item['title']})),
      content: SizedBox(
        width: 440,
        child: SingleChildScrollView(
          child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
            if (m == null) ...[
              Text(tr('Whoever has the link watches this title in the browser, without an account. They see nothing else of the server.'), style: faint),
              const SizedBox(height: 12),
              DropdownButtonFormField<int>(
                initialValue: days,
                decoration: InputDecoration(labelText: tr('Works for')),
                items: [for (final d in const [1, 3, 7, 30]) DropdownMenuItem(value: d, child: Text(d == 1 ? tr('1 day') : tr('{n} days', {'n': d})))],
                onChanged: (v) => days = v ?? 3,
              ),
              DropdownButtonFormField<int>(
                initialValue: plays,
                decoration: InputDecoration(labelText: tr('Can be started')),
                items: [
                  for (final n in const [1, 2, 5, 0])
                    DropdownMenuItem(value: n, child: Text(n == 0 ? tr('as often as they like') : n == 1 ? tr('once') : tr('{n} times', {'n': n}))),
                ],
                onChanged: (v) => plays = v ?? 1,
              ),
              TextField(controller: note, maxLength: 60, decoration: InputDecoration(labelText: tr('Who it is for (only you see this)'))),
            ] else ...[
              Center(child: QrImageView(data: '${m['link']}', size: 160, backgroundColor: Colors.white)),
              const SizedBox(height: 8),
              SelectableText('${m['link']}', style: const TextStyle(fontWeight: FontWeight.w600)),
              Text(tr('The link works until {date}.', {'date': date(m['expiresAt'])}), style: faint),
            ],
            if (!publicUrl)
              Padding(
                padding: const EdgeInsets.only(top: 8),
                child: Text(tr('No public address is set in the server settings, so the link has the address you use right now. From outside your home it only works if that address can be reached from there.'), style: faint),
              ),
            if (shares.isNotEmpty) ...[
              const SizedBox(height: 12),
              Text(tr('Guest links'), style: const TextStyle(fontWeight: FontWeight.w600)),
              for (final s in shares)
                Row(children: [
                  Expanded(
                    child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                      Text([name(s), '${s['note'] ?? ''}'].where((x) => x.isNotEmpty).join(' · '), style: TextStyle(color: s['active'] == true ? null : context.faint)),
                      Text('${used(s)} · ${tr('until {date}', {'date': date(s['expiresAt'])})}', style: faint),
                    ]),
                  ),
                  if (s['active'] == true) IconButton(tooltip: tr('Copy link'), onPressed: () => copy(s), icon: const Icon(Icons.copy, size: 20)),
                  IconButton(tooltip: tr('End'), onPressed: () => end(s), icon: const Icon(Icons.link_off, size: 20)),
                ]),
            ],
          ]),
        ),
      ),
      actions: [
        TextButton(onPressed: () => Navigator.pop(context), child: Text(tr('Close'))),
        if (m == null) FilledButton(onPressed: busy ? null : make, child: Text(tr('Create link'))) else FilledButton(onPressed: () => copy(m), child: Text(tr('Copy link'))),
      ],
    );
  }
}
