// Light or dark and the accent before the first paint (no flash): the choice kept in this browser
// (src/look.ts keeps it there; a file of its own, as the page allows no inline scripts).
// Before that: where the classic web app was chosen in this browser ("Classic web app" in the menu; "New web
// app" there takes it back), on to it at /classic/ with the same #address, so links to a title, an invite or a
// password reset open the same page there.
(function () {
  try { if (localStorage.getItem('webApp') === 'classic') { location.replace('/classic/' + location.hash); return; } } catch (e) { /* storage blocked: stay here */ }
  var d = document.documentElement, c = 'system', a = 'rose';
  try { c = localStorage.getItem('theme') || c; a = localStorage.getItem('accent') || a; } catch (e) { /* storage blocked */ }
  var light = c === 'light' || (c === 'system' && window.matchMedia && matchMedia('(prefers-color-scheme: light)').matches);
  d.setAttribute('data-theme', c === 'oled' ? 'oled' : light ? 'light' : 'dark');
  d.setAttribute('data-accent', a);
  var w = '1', g = '0';
  try { w = localStorage.getItem('watchedDim') || w; g = localStorage.getItem('watchedGray') || g; } catch (e) { /* storage blocked */ }
  d.setAttribute('data-wdim', w); d.setAttribute('data-wgray', g);
})();
