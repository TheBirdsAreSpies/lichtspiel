// The marks of the review sites beside their scores on a title's page (the same as the classic app's).
// Each gets the score as a number (percent for the Rotten Tomatoes ones), for marks that change with it.
export const SCORE_MARKS: Record<string, (n: number) => string> = {
  imdb: () => '<svg viewBox="0 0 64 32" aria-hidden="true"><rect width="64" height="32" rx="5" fill="#f5c518"/><text x="32" y="23" text-anchor="middle" font-family="Arial,Helvetica,sans-serif" font-weight="900" font-size="19" fill="#000">IMDb</text></svg>',
  rotten_tomatoes: (pct: number) => pct >= 60
    ? '<svg viewBox="0 0 32 32" aria-hidden="true"><circle cx="16" cy="18.5" r="12" fill="#fa320a"/><path fill="#00912d" d="M10 5.5c2.6.4 4.6 1.8 5.8 4 .9-2.3 2.8-3.6 5.4-3.7-.8 1.6-1.9 2.7-3.3 3.5 2 .1 3.8.8 5.1 2.2-2.4.5-4.8.3-7-.6-1.9 1.3-4.2 1.8-6.8 1.4 1.4-1.2 2.9-2 4.6-2.3-1.6-1-2.9-2.5-3.8-4.5z"/></svg>'
    : '<svg viewBox="0 0 32 32" aria-hidden="true"><path fill="#0ac855" d="M16 2.5l2.6 6.4 5.9-3.3-1.6 6.7 6.6 1.6-5.6 4 3.8 5.8-6.8-.9-.5 6.9-4.4-5.2-4.4 5.2-.5-6.9-6.8.9 3.8-5.8-5.6-4 6.6-1.6-1.6-6.7 5.9 3.3z"/></svg>',
  metacritic: (n: number) => `<svg viewBox="0 0 32 32" aria-hidden="true"><rect width="32" height="32" rx="6" fill="${n >= 61 ? '#00ce7a' : n >= 40 ? '#ffbd3f' : '#ff6874'}"/><text x="16" y="23" text-anchor="middle" font-family="Arial,Helvetica,sans-serif" font-weight="900" font-size="19" fill="#1a1a1a">M</text></svg>`,
  // The audience score of Rotten Tomatoes (Popcornmeter): a full bucket of popcorn, tipped over below 60 %.
  rotten_tomatoes_audience: (pct: number) => pct >= 60
    ? '<svg viewBox="0 0 32 32" aria-hidden="true"><path fill="#fa320a" d="M8 14h16l-2 15H10z"/><path fill="#fff" d="M12 14h2l.5 15h-2zm6 0h2l-.5 15h-2z" opacity=".55"/><g fill="#ffd34d"><circle cx="10" cy="11" r="3.4"/><circle cx="16" cy="8.5" r="4"/><circle cx="22" cy="11" r="3.4"/><circle cx="13" cy="12.5" r="3"/><circle cx="19" cy="12.5" r="3"/></g></svg>'
    : '<svg viewBox="0 0 32 32" aria-hidden="true"><path fill="#7a7f86" d="M2 18.5L17 14V29H2z"/><path fill="#fff" d="M2 21.5L17 18.5V20.5L2 23zM2 25.3L17 23.5V25.5L2 27z" opacity=".55"/><g fill="#ffd34d"><circle cx="19.5" cy="26.5" r="3"/><circle cx="20.5" cy="21.5" r="2.6"/><circle cx="24.5" cy="27.4" r="2.6"/><circle cx="25" cy="23.6" r="2"/><circle cx="28.6" cy="28.4" r="1.9"/></g></svg>',
  // AniList's average score, in percent.
  anilist: () => '<svg viewBox="0 0 32 32" aria-hidden="true"><rect width="32" height="32" rx="6" fill="#152232"/><text x="16" y="22" text-anchor="middle" font-family="Arial,Helvetica,sans-serif" font-weight="900" font-size="15" fill="#3db4f2">AL</text></svg>',
  tmdb: () => '<svg viewBox="0 0 70 32" aria-hidden="true"><defs><linearGradient id="tmdb-mark" x1="0" x2="1"><stop offset="0" stop-color="#90cea1"/><stop offset=".56" stop-color="#3cbec9"/><stop offset="1" stop-color="#00b3e5"/></linearGradient></defs><rect width="70" height="32" rx="16" fill="url(#tmdb-mark)"/><text x="35" y="22" text-anchor="middle" font-family="Arial,Helvetica,sans-serif" font-weight="900" font-size="16" fill="#0d253f">TMDB</text></svg>',
};

// The small logos in front of a title's links ("More: IMDb · TMDB · Letterboxd"), by the link's name.
const dots = (cs: string[]) => `<svg viewBox="0 0 46 16" aria-hidden="true">${cs.map((c, i) => `<circle cx="${8 + i * 15}" cy="8" r="7" fill="${c}"/>`).join('')}</svg>`;
const box = (text: string, bg: string, fg: string, w = 32) => `<svg viewBox="0 0 ${w} 32" aria-hidden="true"><rect width="${w}" height="32" rx="6" fill="${bg}"/><text x="${w / 2}" y="22" text-anchor="middle" font-family="Arial,Helvetica,sans-serif" font-weight="900" font-size="15" fill="${fg}">${text}</text></svg>`;
export const LINK_MARKS: Record<string, string> = {
  IMDb: SCORE_MARKS.imdb(0),
  TMDB: SCORE_MARKS.tmdb(0),
  'Rotten Tomatoes': SCORE_MARKS.rotten_tomatoes(100),
  AniList: SCORE_MARKS.anilist(0),
  Letterboxd: dots(['#ff8000', '#00e054', '#40bcf4']),
  TVmaze: box('TV', '#3c948b', '#fff'),
  MyAnimeList: box('MAL', '#2e51a2', '#fff', 44),
  Wikipedia: '<svg viewBox="0 0 32 32" aria-hidden="true"><circle cx="16" cy="16" r="16" fill="#fff"/><text x="16" y="23" text-anchor="middle" font-family="Georgia,serif" font-weight="600" font-size="20" fill="#000">W</text></svg>',
  Wikidata: '<svg viewBox="0 0 34 24" aria-hidden="true"><rect x="0" width="4" height="24" fill="#990000"/><rect x="6" width="6" height="24" fill="#339966"/><rect x="14" width="4" height="24" fill="#006699"/><rect x="20" width="6" height="24" fill="#990000"/><rect x="28" width="4" height="24" fill="#339966"/></svg>',
};
