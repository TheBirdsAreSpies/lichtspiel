import 'dart:async';
import 'package:material_ui/material_ui.dart';
import 'package:media_kit/media_kit.dart';
import '../i18n.dart';

/// Under the player's writing, so it can be read over a bright picture as well.
const playerShadow = [Shadow(blurRadius: 4, color: Colors.black87)];

/// The time of day in the player's top bar, or (with [ends]) "ends at 21:47" in the line under the title (as
/// in the web apps): when the title ends at the speed it plays, also while paused, so the end moves on with
/// the clock as in Plex. [lead] goes in front of it (" · " after what stands before), only when it shows.
class PlayerClock extends StatefulWidget {
  const PlayerClock({super.key, required this.player, this.ends = false, this.lead = ''});
  final Player player;
  final bool ends;
  final String lead;

  @override
  State<PlayerClock> createState() => _PlayerClockState();
}

class _PlayerClockState extends State<PlayerClock> {
  late final Timer timer;

  @override
  void initState() {
    super.initState();
    timer = Timer.periodic(const Duration(seconds: 1), (_) { if (mounted) setState(() {}); });
  }

  @override
  void dispose() {
    timer.cancel();
    super.dispose();
  }

  String hm(DateTime d) => MaterialLocalizations.of(context)
      .formatTimeOfDay(TimeOfDay.fromDateTime(d), alwaysUse24HourFormat: MediaQuery.alwaysUse24HourFormatOf(context));

  @override
  Widget build(BuildContext context) {
    if (!widget.ends) {
      return Padding(padding: const EdgeInsets.symmetric(horizontal: 8), child: Text(hm(DateTime.now()), style: const TextStyle(fontSize: 16, color: Colors.white, shadows: playerShadow)));
    }
    final st = widget.player.state;
    final left = st.duration - st.position;
    if (st.duration == Duration.zero || left.isNegative) return const SizedBox();
    final rate = st.rate > 0 ? st.rate : 1.0;
    final end = DateTime.now().add(Duration(milliseconds: (left.inMilliseconds / rate).round()));
    return Text('${widget.lead}${tr('ends at {time}', {'time': hm(end)})}', maxLines: 1, overflow: TextOverflow.ellipsis, style: const TextStyle(fontSize: 12, color: Colors.white60));
  }
}
