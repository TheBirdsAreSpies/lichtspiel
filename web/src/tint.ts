// A title's page with its picture switched off takes on the picture's colours, as in Plex: one in each corner,
// made dark (light in the light theme) so the page reads over them. The classic app has the same in app.js
// (pictureTint).

const cache = new Map<string, string>();

// A colour [r, g, b] as one for a page's background: its hue kept, not too bright a colour, dark or light.
function shade([r, g, b]: number[], light: boolean): string {
  r /= 255; g /= 255; b /= 255;
  const max = Math.max(r, g, b), min = Math.min(r, g, b), d = max - min, l = (max + min) / 2;
  let h = 0;
  if (d) h = max === r ? ((g - b) / d) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
  const s = d ? d / (1 - Math.abs(2 * l - 1)) : 0;
  return `hsl(${Math.round(((h * 60) + 360) % 360)} ${Math.round(Math.min(s, 0.55) * 100)}% ${light ? 88 : 18}%)`;
}

/** The CSS background for a page in the colours of the picture at `src` (same site), or '' if it cannot be read. */
export function pictureTint(src: string): Promise<string> {
  const light = document.documentElement.dataset.theme === 'light';
  const key = (light ? 'l:' : 'd:') + src;
  const known = cache.get(key);
  if (known !== undefined) return Promise.resolve(known);
  return new Promise(done => {
    const img = new Image();
    img.onload = () => {
      let css = '';
      try {
        // Small, then each quarter's average: the colour of each corner.
        const n = 32, c = document.createElement('canvas');
        c.width = n; c.height = n;
        const x = c.getContext('2d', { willReadFrequently: true })!;
        x.drawImage(img, 0, 0, n, n);
        const px = x.getImageData(0, 0, n, n).data;
        const q = [0, 1, 2, 3].map(() => [0, 0, 0]);
        for (let y = 0; y < n; y++) for (let i = 0; i < n; i++) {
          const o = (y * n + i) * 4, t = q[(y < n / 2 ? 0 : 2) + (i < n / 2 ? 0 : 1)];
          t[0] += px[o]; t[1] += px[o + 1]; t[2] += px[o + 2];
        }
        const avg = q.map(t => t.map(v => v / (n * n / 4)));
        const all = [0, 1, 2].map(k => avg.reduce((s, t) => s + t[k], 0) / 4);
        const [tl, tr, bl, br] = avg.map(t => shade(t, light));
        css = `radial-gradient(ellipse at 0% 0%, ${tl}, transparent 70%), radial-gradient(ellipse at 100% 0%, ${tr}, transparent 70%), `
          + `radial-gradient(ellipse at 100% 100%, ${br}, transparent 70%), radial-gradient(ellipse at 0% 100%, ${bl}, transparent 70%), ${shade(all, light)}`;
      } catch { /* a picture from elsewhere cannot be read */ }
      cache.set(key, css);
      done(css);
    };
    img.onerror = () => { cache.set(key, ''); done(''); };
    img.src = src;
  });
}
