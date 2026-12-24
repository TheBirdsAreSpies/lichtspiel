// The video codecs this browser plays besides H.264 (Chrome with a hardware decoder plays HEVC): sent along
// (videoCodecs=…) so the server does not convert what the browser can show itself.
export const CLIENT_CODECS = (() => {
  const v = document.createElement('video'), ok = (type: string) => { try { return !!v.canPlayType(type); } catch { return false; } };
  return [ok('video/mp4; codecs="hvc1.1.6.L153.B0"') ? 'hevc' : '', ok('video/webm; codecs="vp9"') ? 'vp9' : '', ok('video/mp4; codecs="av01.0.08M.08"') ? 'av1' : ''].filter(Boolean).join(',');
})();

/** The query for GET …/decision when only asking how this browser would play a title (Media info). */
export const codecsQuery = () => (CLIENT_CODECS ? `?videoCodecs=${CLIENT_CODECS}` : '');
