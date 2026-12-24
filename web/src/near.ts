// A row's pictures are loaded for the whole row once it is on the screen or close to it: left to the browser,
// those further along come only when they are swiped to (Safari), and are seen fading in. Set on the pictures
// themselves, not through Vue: drawing every card of the row anew for it was felt while scrolling.
import { onBeforeUnmount, watch, type Ref } from 'vue';

export function loadWhenNear(strip: Ref<HTMLElement | null>, margin = 600) {
  let io: IntersectionObserver | null = null;
  const stop = () => { io?.disconnect(); io = null; };
  watch(strip, el => {
    stop();
    if (!el || typeof IntersectionObserver === 'undefined') return;
    io = new IntersectionObserver(es => {
      if (!es.some(x => x.isIntersecting)) return;
      stop();
      el.querySelectorAll<HTMLImageElement>('img[loading=lazy]').forEach(i => { i.loading = 'eager'; });
    }, { rootMargin: `${margin}px 0px` });
    io.observe(el.closest('.lane') || el); // (what is in a row not drawn yet has no place on the page)
  }, { immediate: true, flush: 'post' });
  onBeforeUnmount(stop);
}
