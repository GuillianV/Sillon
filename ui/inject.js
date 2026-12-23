(() => {
  // Rien sur les pages de connexion ni dans les cadres internes.
  if (window.top !== window || location.hostname !== 'music.youtube.com') return;

  // Seul endroit à réparer si YouTube Music change ses pages.
  const SELECTORS = {
    next: 'ytmusic-player-bar .next-button',
    previous: 'ytmusic-player-bar .previous-button',
    playPause: 'ytmusic-player-bar #play-pause-button',
    like: 'ytmusic-player-bar ytmusic-like-button-renderer #button-shape-like button',
    volume: 'ytmusic-player-bar #volume-slider',
    stillThere: 'ytmusic-you-there-renderer',
  };
  // Publicités jointes à chaque morceau dans les réponses de YouTube.
  const AD_FIELDS = ['adPlacements', 'adSlots', 'playerAds', 'adBreakHeartbeatParams'];
  const VOLUME_STEP = 5;
  const USER_PAUSE_MS = 1500;
  const CHECK_AFTER_MS = 2000;

  const find = (name) => document.querySelector(SELECTORS[name]);
  let lastUserAct = 0;
  const markUser = () => { lastUserAct = Date.now(); };

  // --- Style allégé ---
  const sheet = new CSSStyleSheet();
  sheet.replaceSync(__THEME_CSS__);
  const setLightStyle = (on) => {
    const others = document.adoptedStyleSheets.filter((s) => s !== sheet);
    document.adoptedStyleSheets = on ? [...others, sheet] : others;
  };
  setLightStyle(__LIGHT_STYLE__);

  // --- Filtre anti-pub ---
  let adFilter = __AD_FILTER__;
  const setAdFilter = (on) => { adFilter = on; };
  const isObject = (x) => typeof x === 'object' && x !== null;
  const removeAds = (data) => {
    if (!adFilter || !isObject(data)) return data;
    try {
      // Réponse simple, ou petite liste de réponses regroupées.
      const parts = Array.isArray(data) ? data.slice(0, 8) : [data];
      for (const part of parts) {
        for (const target of [part, part?.playerResponse]) {
          if (!isObject(target)) continue;
          for (const field of AD_FIELDS) if (field in target) delete target[field];
        }
      }
    } catch { /* La réponse reste utilisable telle quelle. */ }
    return data;
  };
  const parse = JSON.parse;
  JSON.parse = function (...args) { return removeAds(parse.apply(this, args)); };
  const readJson = Response.prototype.json;
  Response.prototype.json = function () { return readJson.call(this).then(removeAds); };

  // --- Commandes ---
  const changeVolume = (delta) => {
    const slider = find('volume');
    if (!slider) return;
    slider.value = Math.max(0, Math.min(100, Number(slider.value) + delta));
    slider.dispatchEvent(new CustomEvent('change', { bubbles: true }));
  };
  const commands = {
    next: () => find('next')?.click(),
    previous: () => find('previous')?.click(),
    playPause: () => find('playPause')?.click(),
    like: () => find('like')?.click(),
    volumeUp: () => changeVolume(VOLUME_STEP),
    volumeDown: () => changeVolume(-VOLUME_STEP),
  };
  Object.defineProperty(window, '__sillon', {
    value: Object.freeze({
      run: (name) => { markUser(); commands[name]?.(); },
      setLightStyle,
      setAdFilter,
    }),
  });

  // --- Journal des pauses non demandées : une cause, jamais de titre ---
  for (const type of ['pointerdown', 'keydown']) {
    window.addEventListener(type, markUser, { capture: true, passive: true });
  }
  // Touches multimédia et casque passent par ici, pas par le clavier.
  const session = navigator.mediaSession;
  if (session) {
    const original = session.setActionHandler.bind(session);
    session.setActionHandler = (action, handler) =>
      original(action, handler && ((details) => { markUser(); return handler(details); }));
  }

  const visible = (el) => !!el && el.getClientRects().length > 0;
  const cause = (video) => {
    if (visible(find('stillThere'))) return 'still-there';
    if (!navigator.onLine) return 'offline';
    if (video.error) return 'media-error';
    if (video.readyState < HTMLMediaElement.HAVE_FUTURE_DATA) return 'buffering';
    return 'unknown';
  };
  const report = (video) => window.ipc?.postMessage(`pause:${cause(video)}`);

  let timer = 0;
  const checkLater = (video, stillStopped) => {
    clearTimeout(timer);
    timer = setTimeout(() => { if (stillStopped()) report(video); }, CHECK_AFTER_MS);
  };
  // Les événements média ne remontent pas : on les prend en phase de capture.
  document.addEventListener('pause', ({ target: v }) => {
    if (!(v instanceof HTMLVideoElement)) return;
    if (v.ended || Date.now() - lastUserAct < USER_PAUSE_MS) return;
    checkLater(v, () => v.paused && !v.ended);
  }, true);
  document.addEventListener('waiting', ({ target: v }) => {
    if (!(v instanceof HTMLVideoElement)) return;
    checkLater(v, () => !v.paused && v.readyState < HTMLMediaElement.HAVE_FUTURE_DATA);
  }, true);
  document.addEventListener('playing', () => clearTimeout(timer), true);
})();
