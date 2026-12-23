import 'package:material_ui/material_ui.dart';
import 'package:shared_preferences/shared_preferences.dart';

/// Dark, light or pure black (OLED), and the accent colour, like the web app: "system" (the default) follows
/// the device; both choices are kept on the device and with the account (prefs "theme" and "accent"),
/// so the web app and this app agree.
class AppTheme {
  static const darkBg = Color(0xFF121212);
  static const lightBg = Color(0xFFF4F5F7);

  static const choices = ['system', 'light', 'dark', 'oled'];

  /// Accent colours: [on dark, on light]. The first one is the default.
  static const accents = <String, List<Color>>{
    'rose': [Color(0xFFFF5E7E), Color(0xFFD12C55)],
    'amber': [Color(0xFFF2A516), Color(0xFFD98E04)],
    'blue': [Color(0xFF4C9AFF), Color(0xFF1F66C2)],
    'green': [Color(0xFF3ECF75), Color(0xFF1B8A45)],
    'red': [Color(0xFFFF6B61), Color(0xFFC9362E)],
    'violet': [Color(0xFFA78BFA), Color(0xFF6D4AD6)],
  };

  static final choice = ValueNotifier<String>('system');
  static final accent = ValueNotifier<String>('rose');
  static Listenable get changes => Listenable.merge([choice, accent]);
  /// Watched posters (as the web apps' Settings → Watched indicator, prefs "watchedDim" and "watchedGray"):
  /// darker (the default) or not, black and white or not.
  static final watchedDim = ValueNotifier<bool>(true);
  static final watchedGray = ValueNotifier<bool>(false);
  static Listenable get watchedLook => Listenable.merge([watchedDim, watchedGray]);

  static String _theme(Object? s) => choices.contains('$s') ? '$s' : 'system';
  static String _accent(Object? s) => accents.containsKey('$s') ? '$s' : 'rose';

  static ThemeMode get mode => switch (choice.value) { 'light' => ThemeMode.light, 'dark' || 'oled' => ThemeMode.dark, _ => ThemeMode.system };

  /// Reads the choices saved on this device (before the first screen).
  static Future<void> load() async {
    try {
      final p = await SharedPreferences.getInstance();
      choice.value = _theme(p.getString('theme'));
      accent.value = _accent(p.getString('accent'));
      watchedDim.value = p.getBool('watchedDim') ?? true;
      watchedGray.value = p.getBool('watchedGray') ?? false;
    } catch (_) {}
  }

  /// New choices: shown at once and kept on the device. (The caller sends them to the account.)
  static Future<void> set({String? theme, String? accentName, bool? dim, bool? gray}) async {
    if (theme != null) choice.value = _theme(theme);
    if (accentName != null) accent.value = _accent(accentName);
    if (dim != null) watchedDim.value = dim;
    if (gray != null) watchedGray.value = gray;
    try {
      final p = await SharedPreferences.getInstance();
      if (theme != null) await p.setString('theme', choice.value);
      if (accentName != null) await p.setString('accent', accent.value);
      if (dim != null) await p.setBool('watchedDim', dim);
      if (gray != null) await p.setBool('watchedGray', gray);
    } catch (_) {}
  }

  /// The account's choices (from GET /api/me) win over the ones on the device, like the other settings.
  static Future<void> adopt(Object? me) async {
    final prefs = me is Map ? me['prefs'] : null;
    if (prefs is! Map) return;
    bool? flag(Object? v) => v == null ? null : '$v' == '1';
    await set(
      theme: prefs['theme'] == null ? null : '${prefs['theme']}',
      accentName: prefs['accent'] == null ? null : '${prefs['accent']}',
      dim: flag(prefs['watchedDim']),
      gray: flag(prefs['watchedGray']),
    );
  }

  static Color accentColor(bool dark) => accents[accent.value]![dark ? 0 : 1];

  /// What is written on the accent colour (a badge's number, a button's text): the same as the web apps'
  /// --accent-text (web-vue/src/style.css), dark on the light accents of the dark theme. A brightness threshold
  /// put white on violet, blue and red there, which reads badly (2.7:1).
  static Color onAccentColor(bool dark) => switch ((accent.value, dark)) {
        ('amber', _) => const Color(0xFF16120A),
        ('blue', true) => const Color(0xFF08141F),
        ('green', true) => const Color(0xFF07170D),
        ('red', true) => const Color(0xFF1F0A08),
        ('violet', true) => const Color(0xFF14102A),
        _ => Colors.white,
      };

  static ThemeData get dark {
    final oled = choice.value == 'oled';
    return ThemeData.dark(useMaterial3: true).copyWith(
      colorScheme: _scheme(true, oled),
      tabBarTheme: _tabs(true),
      cardTheme: _card(oled ? const Color(0xFF0B0C0D) : const Color(0xFF1C2025), oled ? const Color(0xFF25282C) : const Color(0xFF2E343B)),
      scaffoldBackgroundColor: oled ? Colors.black : darkBg,
      appBarTheme: _bar(oled ? Colors.black : darkBg),
      dialogTheme: _dialog(oled ? const Color(0xFF0B0C0D) : const Color(0xFF1C2025)),
      canvasColor: oled ? const Color(0xFF0B0C0D) : const Color(0xFF1C2025),
      popupMenuTheme: oled ? _popup(const Color(0xFF0B0C0D), const Color(0xFF25282C)) : _popup(const Color(0xFF1C2025), const Color(0xFF2E343B)),
      menuTheme: MenuThemeData(style: oled ? _menuStyle(const Color(0xFF0B0C0D), const Color(0xFF25282C)) : _menuStyle(const Color(0xFF1C2025), const Color(0xFF2E343B))),
      dropdownMenuTheme: DropdownMenuThemeData(menuStyle: oled ? _menuStyle(const Color(0xFF0B0C0D), const Color(0xFF25282C)) : _menuStyle(const Color(0xFF1C2025), const Color(0xFF2E343B))),
      snackBarTheme: oled ? _snack(const Color(0xFF17191B), const Color(0xFF25282C), const Color(0xFFECEEF1), true) : _snack(const Color(0xFF252A30), const Color(0xFF2E343B), const Color(0xFFECEEF1), true),
    );
  }

  /// The colours of buttons, switches, chips and surfaces: the accent as it is and the web apps' neutral greys.
  /// (Material 3 derives them all from the accent: a paler accent, and greys with a tint of it.)
  static ColorScheme _scheme(bool dark, bool oled) {
    final accent = accentColor(dark), on = onAccentColor(dark);
    final bg = oled ? Colors.black : dark ? darkBg : lightBg;
    final panel = oled ? const Color(0xFF0B0C0D) : dark ? const Color(0xFF1C2025) : Colors.white;
    final panel2 = oled ? const Color(0xFF17191B) : dark ? const Color(0xFF252A30) : const Color(0xFFECEEF2);
    final line = oled ? const Color(0xFF25282C) : dark ? const Color(0xFF2E343B) : const Color(0xFFD9DDE3);
    final text = dark ? const Color(0xFFECEEF2) : const Color(0xFF1B1F24);
    final quiet = dark ? const Color(0xFF9AA0AB) : const Color(0xFF5B646F);
    // What is chosen (a segment, a chip, the menu's mark): the accent, faint on the panel.
    final chosen = Color.alphaBlend(accent.withValues(alpha: dark ? .26 : .16), panel);
    return ColorScheme.fromSeed(seedColor: accent, brightness: dark ? Brightness.dark : Brightness.light).copyWith(
      primary: accent,
      onPrimary: on,
      primaryContainer: chosen,
      onPrimaryContainer: text,
      secondary: accent,
      onSecondary: on,
      secondaryContainer: chosen,
      onSecondaryContainer: text,
      surface: bg,
      onSurface: text,
      onSurfaceVariant: quiet,
      surfaceContainerLowest: bg,
      surfaceContainerLow: panel,
      surfaceContainer: panel,
      surfaceContainerHigh: panel2,
      surfaceContainerHighest: panel2,
      outline: Color.alphaBlend(quiet.withValues(alpha: .55), panel),
      outlineVariant: line,
      surfaceTint: Colors.transparent,
    );
  }

  /// Tabs as wide as their names, in the middle; under the mouse a faint, rounded mark instead of a hard box.
  static TabBarThemeData _tabs(bool dark) {
    final accent = accentColor(dark);
    return TabBarThemeData(
      splashBorderRadius: const BorderRadius.vertical(top: Radius.circular(10)),
      overlayColor: WidgetStateProperty.resolveWith((s) => s.contains(WidgetState.pressed)
          ? accent.withValues(alpha: .16)
          : s.contains(WidgetState.focused)
              ? accent.withValues(alpha: .20)
              : s.contains(WidgetState.hovered)
                  ? accent.withValues(alpha: .10)
                  : null),
    );
  }

  /// Cards as the web apps' panels: the panel colour with a hairline.
  static CardThemeData _card(Color bg, Color line) => CardThemeData(
        color: bg,
        surfaceTintColor: Colors.transparent,
        elevation: 0,
        shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(12), side: BorderSide(color: line)),
      );

  /// Dialogs as the web apps' modal: the neutral panel colour (--panel), 12 corners. (Material 3 would tint
  /// them with the accent colour, a violet grey with the violet accent.)
  static DialogThemeData _dialog(Color bg) => DialogThemeData(
        backgroundColor: bg,
        surfaceTintColor: Colors.transparent,
        shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(12)),
      );

  /// Open menus and drop-downs as the web apps' menu: the neutral panel colour (--panel) with a hairline (--line)
  /// and 10 corners. (Material 3 would tint them with the accent colour; a drop-down's list took the old grey
  /// canvas colour, #303030, hence canvasColor.)
  static RoundedRectangleBorder _menuShape(Color line) => RoundedRectangleBorder(borderRadius: BorderRadius.circular(10), side: BorderSide(color: line));
  static PopupMenuThemeData _popup(Color bg, Color line) =>
      PopupMenuThemeData(color: bg, surfaceTintColor: Colors.transparent, elevation: 8, shape: _menuShape(line));
  static MenuStyle _menuStyle(Color bg, Color line) => MenuStyle(
        backgroundColor: WidgetStatePropertyAll(bg),
        surfaceTintColor: const WidgetStatePropertyAll(Colors.transparent),
        elevation: const WidgetStatePropertyAll(8),
        shape: WidgetStatePropertyAll(_menuShape(line)),
      );

  /// Messages at the bottom as the web apps' toast: a small box in the panel colour with a hairline, floating
  /// in the middle, the action in the accent colour (Material 3 would put a full-width bar in the opposite
  /// colour there: light on the dark theme).
  static SnackBarThemeData _snack(Color bg, Color line, Color text, bool dark) => SnackBarThemeData(
        behavior: SnackBarBehavior.floating,
        backgroundColor: bg,
        contentTextStyle: TextStyle(color: text, fontSize: 14),
        actionTextColor: accentColor(dark),
        elevation: 4,
        insetPadding: const EdgeInsets.fromLTRB(12, 0, 12, 22), // (the width: in main.dart)
        shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(8), side: BorderSide(color: line)),
      );

  /// The top bar in the page's colour, and it stays so when the page scrolls under it (Material 3 would tint it
  /// then), as in the web apps.
  static AppBarTheme _bar(Color bg) => AppBarTheme(backgroundColor: bg, surfaceTintColor: Colors.transparent, scrolledUnderElevation: 0);

  static ThemeData get light => ThemeData.light(useMaterial3: true).copyWith(
        colorScheme: _scheme(false, false),
        tabBarTheme: _tabs(false),
        cardTheme: _card(Colors.white, const Color(0xFFD9DDE3)),
        scaffoldBackgroundColor: lightBg,
        appBarTheme: _bar(lightBg),
        dialogTheme: _dialog(Colors.white),
        canvasColor: Colors.white,
        popupMenuTheme: _popup(Colors.white, const Color(0xFFD9DDE3)),
        menuTheme: MenuThemeData(style: _menuStyle(Colors.white, const Color(0xFFD9DDE3))),
        dropdownMenuTheme: DropdownMenuThemeData(menuStyle: _menuStyle(Colors.white, const Color(0xFFD9DDE3))),
        snackBarTheme: _snack(const Color(0xFFECEEF2), const Color(0xFFD9DDE3), const Color(0xFF1B1F24), false),
      );
}

/// The colours the screens used to write as Colors.white54 and so on, for either theme.
/// (They read the theme, so a screen follows when it changes.)
extension Palette on BuildContext {
  bool get isDark => Theme.of(this).brightness == Brightness.dark;

  /// The accent colour (stars, badges, marks) and the colour of what is written on it.
  Color get accent => AppTheme.accentColor(isDark);
  Color get onAccent => AppTheme.onAccentColor(isDark);

  /// Secondary text (was white60), quieter text and icons (white54), the quietest (white38).
  Color get dim => isDark ? Colors.white60 : Colors.black54;
  Color get faint => isDark ? Colors.white54 : Colors.black45;
  Color get ghost => isDark ? Colors.white38 : Colors.black38;

  /// Text just below the main colour (was white70).
  Color get soft => isDark ? Colors.white70 : Colors.black87;

  /// Hairlines and quiet fills (was white10 and white12).
  Color get hair => isDark ? Colors.white10 : Colors.black12;
  Color get hair2 => isDark ? Colors.white12 : Colors.black12;

  /// Meaning colours: bright on dark, deeper on light so they can be read.
  Color get good => isDark ? Colors.greenAccent : Colors.green.shade700;
  Color get bad => isDark ? Colors.redAccent : Colors.red.shade700;
  Color get warn => isDark ? Colors.orangeAccent : Colors.orange.shade800;
  Color get info => isDark ? Colors.lightBlueAccent : Colors.blue.shade700;
  Color get gold => isDark ? Colors.amber : Colors.amber.shade800;
}
