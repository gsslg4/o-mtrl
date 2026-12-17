(() => {
  const $ = (id) => document.getElementById(id);
  const audio = document.querySelector('audio');
  const bridge = window.tauriBridge;

  // Populate SVG icons
  for (const el of document.querySelectorAll('[data-icon]')) {
    el.innerHTML = icon(el.dataset.icon);
  }

  let all = [];
  let collections = [];
  let owcRows = [];
  let roots = [];
  let shown = [];
  let queue = [];
  let current = null;
  let page = 'Все';
  let filter = 'Все';
  let sortMode = 'new';
  let activeCollection = null;
  let activePlaylist = null;
  let activeOwcYear = null;
  let activeProfileList = null; // 'favorites' | 'played'
  let owcLocalOnly = false;

  let ownerProfile = JSON.parse(localStorage.omtrlProfile || 'null');
  let guestProfile = null;
  const stats = JSON.parse(localStorage.listening || '{"tracks":{},"days":{},"modes":{}}');
  let listenState = { seconds: 0, counted: false, now: performance.now(), position: 0 };
  let lastStatsSave = 0;

  function updateRailAvatar() {
    const el = $('railAvatar');
    if (!el) return;
    if (ownerProfile?.avatar) {
      el.innerHTML = `<img src="${ownerProfile.avatar}" alt="">`;
    } else {
      el.innerHTML = icon('user');
    }
  }
  updateRailAvatar();

  function tickListening() {
    if (!current || current.source === 'превью' || audio.paused || audio.seeking || !Number.isFinite(audio.duration)) return;
    const s = music.sample(listenState, audio.currentTime, performance.now(), audio.playbackRate, audio.duration);
    if (!s) return;
    music.record(stats, current, s.seconds, s.played, speed);
    if (s.played || performance.now() - lastStatsSave > 5000) {
      lastStatsSave = performance.now();
      localStorage.listening = JSON.stringify(stats);
    }
  }
  let speed = localStorage.speed || 'nm';
  const speeds = { ht: 0.75, nm: 1, dt: 1.5, nc: 1.5 };

  // Nightcore drums engine
  const ncEngine = typeof createNightcore === 'function' ? createNightcore(audio, $('drumsToggle')) : null;

  let fav = new Set(JSON.parse(localStorage.fav || '[]'));
  let playlists = JSON.parse(localStorage.playlists || '[]');
  let discordEnabled = localStorage.discord !== '0';

  const trackKey = (t) => (t ? `${t.artist || ''} - ${t.title || ''}`.toLowerCase() : '');
  const fmt = (s) => {
    if (!Number.isFinite(s) || s < 0) return '0:00';
    const m = Math.floor(s / 60);
    const sec = Math.floor(s % 60);
    return `${m}:${sec < 10 ? '0' : ''}${sec}`;
  };

  function toast(msg, duration = 2600) {
    const el = $('toast');
    el.textContent = msg;
    el.hidden = false;
    clearTimeout(toast.t);
    toast.t = setTimeout(() => { el.hidden = true; }, duration);
  }

  // Wavy MD3 Expressive Progress Bar
  window.createWavySlider($('wavyCanvas'), audio, (ratio, commit) => {
    if (!audio.duration) return;
    const t = ratio * audio.duration;
    $('elapsed').textContent = fmt(t);
    if (commit) audio.currentTime = t;
  });

  audio.addEventListener('timeupdate', () => {
    $('elapsed').textContent = fmt(audio.currentTime);
    $('duration').textContent = fmt(audio.duration);
    tickListening();
  });

  // Volume
  const volEl = $('volume');
  const miniVolEl = $('miniVolume');
  const savedVol = Number(localStorage.volume ?? 40);
  function setVol(v) {
    v = Math.max(0, Math.min(100, Number(v)));
    volEl.value = v;
    if (miniVolEl) miniVolEl.value = v;
    audio.volume = v / 100;
    audio.muted = v === 0;
    localStorage.volume = v;
    volEl.style.setProperty('--progress', `${v}%`);
    if (miniVolEl) miniVolEl.style.setProperty('--progress', `${v}%`);
    const ic = icon(audio.muted ? 'mute' : 'volume');
    $('mute').innerHTML = ic;
    if ($('miniMute')) $('miniMute').innerHTML = ic;
  }
  setVol(savedVol);
  volEl.oninput = () => setVol(volEl.value);
  if (miniVolEl) miniVolEl.oninput = () => setVol(miniVolEl.value);
  $('mute').onclick = () => {
    audio.muted = !audio.muted;
    const ic = icon(audio.muted ? 'mute' : 'volume');
    $('mute').innerHTML = ic;
    if ($('miniMute')) $('miniMute').innerHTML = ic;
  };
  const playerCard = document.querySelector('.player-card');
  if ($('miniMute')) {
    $('miniMute').onclick = () => playerCard.classList.toggle('vol-open');
  }
  window.addEventListener('keydown', (e) => {
    if (e.key === 'Escape') { playerCard.classList.remove('vol-open'); return; }
    if (['INPUT', 'TEXTAREA', 'SELECT'].includes(document.activeElement?.tagName)) return;
    if (e.code === 'Space') { e.preventDefault(); $('play').click(); }
    else if (e.code === 'ArrowRight') {
      if (e.shiftKey && audio.duration) audio.currentTime = Math.min(audio.duration, audio.currentTime + 5);
      else step(1);
    } else if (e.code === 'ArrowLeft') {
      if (e.shiftKey && audio.duration) audio.currentTime = Math.max(0, audio.currentTime - 5);
      else step(-1);
    } else if (e.code === 'KeyM') $('mute').click();
  });
  playerCard.addEventListener('wheel', (e) => {
    if (window.innerWidth > 520) return;
    e.preventDefault();
    setVol(Number(volEl.value) + (e.deltaY < 0 ? 5 : -5));
  }, { passive: false });

  // Speed mods
  const speedLabels = { ht: 'HT', nm: '1×', dt: 'DT', nc: 'NC' };
  const speedOrder = ['nm', 'dt', 'nc', 'ht'];
  function applySpeed(s) {
    speed = s;
    localStorage.speed = s;
    audio.playbackRate = speeds[s] || 1;
    audio.preservesPitch = s !== 'nc';
    for (const btn of document.querySelectorAll('#mods button')) {
      btn.classList.toggle('active', btn.dataset.speed === s);
    }
    if ($('miniSpeed')) $('miniSpeed').textContent = speedLabels[s] || '1×';
    if (ncEngine) ncEngine.enable(s === 'nc');
    syncPresence();
  }
  if ($('miniSpeed')) {
    $('miniSpeed').onclick = () => {
      const next = speedOrder[(speedOrder.indexOf(speed) + 1) % speedOrder.length];
      applySpeed(next);
    };
  }
  for (const btn of document.querySelectorAll('#mods button')) {
    btn.onclick = () => applySpeed(btn.dataset.speed);
  }
  applySpeed(speed);

  function syncPresence() {
    bridge.statusSync({
      label: current ? `${current.artist} — ${current.title}` : 'o!mtrl',
      playing: !audio.paused,
      speed,
      cover: current?.cover || null
    });
    if (discordEnabled) {
      bridge.discord(current && !audio.paused ? {
        title: current.title,
        artist: current.artist,
        setId: current.setId || null,
        speed,
        playing: true,
        position: audio.currentTime || 0,
        duration: audio.duration || 0
      } : null).then((st) => {
        const el = $('discordStatus');
        if (!el) return;
        el.textContent = st === 'connected' ? tr('Активность передана в Discord') : st === 'waiting' ? tr('Ожидание Discord…') : '';
      }).catch(() => {});
    } else {
      bridge.discord(null).then(() => {
        const el = $('discordStatus');
        if (el) el.textContent = '';
      }).catch(() => {});
    }
  }

  // Smooth 60fps MD3E Cover Shape Morpher (Rounded Square <-> 12-petal Scallop)
  let morphVal = 1; // 1 = paused scallop, 0 = playing rounded square
  let morphTarget = 1;
  let morphRaf = 0;
  let morphLast = performance.now();
  const cookiePath = $('md3CookiePath');
  function buildCoverPath(t) {
    const N = 120;
    let d = '';
    for (let i = 0; i < N; i++) {
      const a = (i / N) * Math.PI * 2;
      const c = Math.cos(a), s = Math.sin(a);
      // Rounded square (superellipse p=6)
      const rSq = 0.495 / Math.pow(Math.pow(Math.abs(c), 6) + Math.pow(Math.abs(s), 6), 1 / 6);
      // 12-petal MD3E scallop
      const rPetal = 0.455 + 0.038 * Math.cos(12 * a);
      const r = rSq * (1 - t) + rPetal * t;
      const x = (0.5 + r * c).toFixed(4);
      const y = (0.5 + r * s).toFixed(4);
      d += (i === 0 ? 'M' : 'L') + x + ',' + y;
    }
    return d + 'Z';
  }
  function tickMorph(now) {
    const dt = Math.min(0.05, (now - morphLast) / 1000);
    morphLast = now;
    morphVal += (morphTarget - morphVal) * Math.min(1, dt * 11);
    if (cookiePath) cookiePath.setAttribute('d', buildCoverPath(morphVal));
    if (Math.abs(morphTarget - morphVal) > 0.002) {
      morphRaf = requestAnimationFrame(tickMorph);
    } else {
      morphVal = morphTarget;
      if (cookiePath) cookiePath.setAttribute('d', buildCoverPath(morphVal));
      morphRaf = 0;
    }
  }
  function setMorphTarget(paused) {
    morphTarget = paused ? 1 : 0;
    if (!morphRaf) {
      morphLast = performance.now();
      morphRaf = requestAnimationFrame(tickMorph);
    }
  }
  if (cookiePath) cookiePath.setAttribute('d', buildCoverPath(1));

  function updateUI() {
    document.body.classList.toggle('playing', !audio.paused);
    setMorphTarget(audio.paused);
    $('play').innerHTML = icon(audio.paused ? 'play' : 'pause');
    $('like').classList.toggle('active', fav.has(trackKey(current)));
    for (const row of document.querySelectorAll('#list .row')) {
      row.classList.toggle('selected', row.dataset.audio === current?.audio);
    }
    syncPresence();
  }

  function select(t, play = false) {
    tickListening();
    listenState = { seconds: 0, counted: false, now: performance.now(), position: 0 };
    current = t;
    $('title').textContent = t?.title || 'o!mtrl';
    $('artist').textContent = t?.artist || 'Выберите трек';
    const img = $('image');
    if (t?.cover) {
      img.src = t.cover;
    } else {
      img.removeAttribute('src');
    }
    if (t) {
      if (t.source !== 'превью') localStorage.last = t.audio;
      audio.src = t.audio;
      audio.playbackRate = speeds[speed] || 1;
      audio.preservesPitch = speed !== 'nc';
      if (ncEngine) ncEngine.track(t.map ? bridge.toAssetUrl(t.map) : null);
      if (play) {
        audio.play().catch((err) => {
          console.error('[audio.play]', err, audio.error, audio.src);
          toast(`Не удалось воспроизвести трек: ${err?.message || audio.error?.message || audio.error?.code || 'unknown'}`, 8000);
        });
      }
    } else if (ncEngine) {
      ncEngine.track(null);
    }
    updateUI();
  }

  function step(dir) {
    if (!queue.length) return;
    let idx = queue.findIndex((t) => t.audio === current?.audio);
    if (dir > 0 && $('shuffle').classList.contains('active') && queue.length > 1) {
      idx = Math.floor(Math.random() * queue.length);
    } else {
      idx = (idx + dir + queue.length) % queue.length;
    }
    select(queue[idx], true);
  }

  $('play').onclick = () => {
    if (!current) {
      if (queue.length) select(queue[0], true);
      else $('foldersDlg').showModal();
      return;
    }
    if (audio.paused) audio.play().catch(() => {});
    else audio.pause();
  };
  $('prev').onclick = () => step(-1);
  $('next').onclick = () => step(1);
  $('shuffle').classList.toggle('active', localStorage.shuffle === '1');
  if (localStorage.repeat === '1') {
    $('repeat').classList.add('active');
    audio.loop = true;
  }
  $('shuffle').onclick = () => {
    const on = $('shuffle').classList.toggle('active');
    localStorage.shuffle = on ? '1' : '0';
  };
  $('repeat').onclick = () => {
    const on = $('repeat').classList.toggle('active');
    audio.loop = on;
    localStorage.repeat = on ? '1' : '0';
  };
  audio.onplay = audio.onpause = updateUI;
  audio.addEventListener('loadedmetadata', syncPresence);
  audio.addEventListener('seeked', syncPresence);
  audio.onended = () => step(1);

  $('like').onclick = () => {
    if (!current) return;
    const k = trackKey(current);
    if (fav.has(k)) fav.delete(k);
    else fav.add(k);
    localStorage.fav = JSON.stringify([...fav]);
    updateUI();
    if (page === 'Все' && filter === 'fav') render();
  };

  // Virtualized Track List
  const ROW_H = 68;
  const listEl = $('list');
  function renderTracks(tracks, titleText) {
    shown = tracks;
    $('libraryTitle').textContent = tr(titleText);
    $('count').textContent = tracks.length;
    listEl.innerHTML = '';
    if (!tracks.length) {
      listEl.innerHTML = '<p style="padding:24px;color:var(--md-sys-color-on-surface-variant)">Треки не найдены. Добавьте папку с картами или импортируйте .osz.</p>';
      return;
    }
    const container = document.createElement('div');
    container.className = 'rows';
    container.style.height = `${tracks.length * ROW_H}px`;
    listEl.appendChild(container);

    function paintWindow() {
      const top = listEl.scrollTop;
      const start = Math.max(0, Math.floor(top / ROW_H) - 4);
      const end = Math.min(tracks.length, Math.ceil((top + listEl.clientHeight) / ROW_H) + 4);
      container.innerHTML = '';
      for (let i = start; i < end; i++) {
        const t = tracks[i];
        const row = document.createElement('div');
        row.className = 'row' + (current?.audio === t.audio ? ' selected' : '');
        row.style.top = `${i * ROW_H}px`;
        row.dataset.audio = t.audio;
        row.innerHTML = `
          <span class="index">${String(i + 1).padStart(2, '0')}</span>
          <div class="thumb">${t.cover ? `<img loading="lazy" src="${t.cover}" alt="">` : ''}</div>
          <div class="meta">
            <div>${escapeHtml(t.title)}</div>
            <small>${escapeHtml(t.artist)}${t.mapper ? ` · ${escapeHtml(t.mapper)}` : ''}</small>
          </div>
          <span class="source-pill">${escapeHtml(t.source)}</span>
          ${activePlaylist ? `<button class="pl-rm" title="Убрать из плейлиста">${icon('close')}</button>` : ''}
          <button class="heart ${fav.has(trackKey(t)) ? 'active' : ''}" title="В любимые">${icon('heart')}</button>
        `;
        row.onclick = (e) => {
          if (e.target.closest('.pl-rm')) {
            activePlaylist.songs = activePlaylist.songs.filter((s) => s !== t.audio);
            localStorage.playlists = JSON.stringify(playlists);
            render();
            return;
          }
          if (e.target.closest('.heart')) {
            const k = trackKey(t);
            if (fav.has(k)) fav.delete(k);
            else fav.add(k);
            localStorage.fav = JSON.stringify([...fav]);
            paintWindow();
            updateUI();
            return;
          }
          queue = shown;
          select(t, true);
        };
        container.appendChild(row);
      }
    }
    listEl.onscroll = paintWindow;
    paintWindow();
  }

  function escapeHtml(s) {
    return String(s || '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  }

  function render() {
    const q = $('query').value.trim().toLowerCase();
    $('sources').hidden = page !== 'Все';
    $('owcPool').hidden = !(page === 'owc' && activeOwcYear !== null);
    $('backBtn').hidden = !(activeCollection || activePlaylist || activeOwcYear !== null || activeProfileList !== null);
    $('playListBtn').hidden = !(activeCollection || activePlaylist || activeOwcYear !== null || activeProfileList !== null);

    if (page === 'profile') {
      const person = guestProfile || ownerProfile;
      const bySet = new Map(all.filter((t) => t.setId).map((t) => [t.setId, t]));
      if (activeProfileList && person) {
        const items = person[activeProfileList] || [];
        $('libraryTitle').textContent = `${person.username} · ${activeProfileList === 'favorites' ? 'Любимые' : 'Самые играемые'}`;
        const filtered = items.filter((r) => !q || `${r.title} ${r.artist} ${r.mapper}`.toLowerCase().includes(q));
        $('count').textContent = filtered.length;
        listEl.onscroll = null;
        const mapped = filtered.map((r) => {
          const local = bySet.get(r.setId);
          return local ? { ...local, playCount: r.count } : {
            title: r.title,
            artist: r.artist,
            mapper: r.mapper,
            setId: r.setId,
            playCount: r.count,
            source: 'превью',
            audio: `https://b.ppy.sh/preview/${r.setId}.mp3`,
            cover: `https://assets.ppy.sh/beatmaps/${r.setId}/covers/cover.jpg`
          };
        });
        shown = mapped;
        listEl.innerHTML = mapped.map((t, i) => `
          <div class="row ${current?.audio === t.audio ? 'selected' : ''}" style="position:static" data-pt="${i}">
            <span class="index">${t.playCount ? `${t.playCount}×` : String(i + 1).padStart(2, '0')}</span>
            <div class="thumb">${t.cover ? `<img loading="lazy" src="${t.cover}" alt="">` : ''}</div>
            <div class="meta"><div>${escapeHtml(t.title)}</div><small>${escapeHtml(t.artist)}</small></div>
            <span class="source-pill">${t.source === 'превью' ? 'Превью' : 'На диске'}</span>
          </div>`).join('');
        for (const el of listEl.querySelectorAll('[data-pt]')) {
          el.onclick = () => { queue = mapped; select(mapped[Number(el.dataset.pt)], true); };
        }
        return;
      }

      $('libraryTitle').textContent = person ? person.username : 'Профиль';
      $('count').textContent = '';
      listEl.onscroll = null;

      const totalSec = Object.values(stats.tracks || {}).reduce((s, t) => s + (t.time ?? t.seconds ?? 0), 0);
      const totalHours = totalSec >= 3600 ? `${(totalSec / 3600).toFixed(1)} ч` : `${Math.round(totalSec / 60)} мин`;
      const trackCount = Object.keys(stats.tracks || {}).length;
      const topTracks = Object.values(stats.tracks || {}).sort((a, b) => (b.plays || 0) - (a.plays || 0) || (b.time ?? b.seconds ?? 0) - (a.time ?? a.seconds ?? 0)).slice(0, 8);
      const days = [];
      for (let i = 6; i >= 0; i--) {
        const d = new Date(Date.now() - i * 86400000);
        const key = `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
        days.push({ label: d.toLocaleDateString(undefined, { weekday: 'short' }), sec: stats.days?.[key] || 0 });
      }
      const maxDay = Math.max(1, ...days.map((d) => d.sec));

      listEl.innerHTML = `<div class="profile-wrap">
        <div class="profile-hero">
          ${person?.banner ? `<img class="profile-hero-bg" src="${person.banner}" alt="">` : ''}
          <div class="profile-avatar">${person?.avatar ? `<img src="${person.avatar}" alt="">` : icon('user')}</div>
          <div class="profile-identity">
            <h3>${escapeHtml(person ? person.username : 'Гость osu!')}</h3>
            <small>${person ? `ID: ${person.id}${guestProfile ? ' · Просмотр игрока' : ' · Мой профиль'}` : 'Подключите ник osu!, чтобы видеть любимые карты и статистику'}</small>
          </div>
          <div class="profile-actions">
            ${!person ? `<button id="profLoginBtn" class="btn-filled" style="height:36px;padding:0 16px">Войти через osu!</button>` : `<button id="profRefreshBtn" class="tonal-chip" data-icon="refresh" title="Обновить"></button>`}
            <button id="profFindBtn" class="tonal-chip" data-icon="search">${person ? 'Сменить' : 'Поиск'}</button>
            ${person ? `<button id="profOutBtn" class="tonal-chip" data-icon="close" title="Отключить"></button>` : ''}
          </div>
        </div>
        ${person ? `<div class="osu-lists">
          <button class="osu-list-card" data-plist="favorites"><span>Любимые на osu!</span><b>${person.favorites?.length || 0}</b></button>
          <button class="osu-list-card" data-plist="played"><span>Самые играемые</span><b>${person.played?.length || 0}</b></button>
        </div>` : ''}
        ${!guestProfile ? `
          <div class="profile-stats-grid">
            <div class="stat-box"><b>${totalHours}</b><small>Время прослушивания</small></div>
            <div class="stat-box"><b>${trackCount}</b><small>Уникальных треков</small></div>
            <div class="stat-box"><b>${Object.entries(stats.modes || {}).sort((a, b) => b[1] - a[1])[0]?.[0]?.toUpperCase() || '1×'}</b><small>Любимый мод</small></div>
          </div>
          <div class="profile-days">${days.map((d) => `<div><i style="height:${Math.max(4, Math.round((d.sec / maxDay) * 44))}px"></i><span>${d.label}</span></div>`).join('')}</div>
          ${topTracks.length ? topTracks.map((t, i) => `
            <div class="row" style="position:static">
              <span class="index">${t.plays || 0}×</span>
              <div class="meta"><div>${escapeHtml(t.title)}</div><small>${escapeHtml(t.artist)}</small></div>
            </div>`).join('') : ''}
        ` : ''}
      </div>`;

      for (const el of listEl.querySelectorAll('[data-icon]')) el.innerHTML = icon(el.dataset.icon) + (el.textContent || '');
      const loginBtn = $('profLoginBtn');
      if (loginBtn) loginBtn.onclick = () => bridge.osuLogin().catch(() => toast('Не удалось открыть окно входа'));
      const refBtn = $('profRefreshBtn');
      if (refBtn && person) refBtn.onclick = async () => {
        toast('Обновляем профиль…');
        try {
          const fresh = await bridge.profile(String(person.id));
          if (guestProfile) guestProfile = fresh;
          else { ownerProfile = fresh; localStorage.omtrlProfile = JSON.stringify(fresh); updateRailAvatar(); }
          render();
          toast('Профиль обновлён');
        } catch { toast('Не удалось обновить профиль'); }
      };
      const findBtn = $('profFindBtn');
      if (findBtn) findBtn.onclick = () => { $('connectMsg').textContent = ''; $('connectDlg').showModal(); };
      const outBtn = $('profOutBtn');
      if (outBtn) outBtn.onclick = () => {
        if (guestProfile) guestProfile = null;
        else { ownerProfile = null; localStorage.removeItem('omtrlProfile'); updateRailAvatar(); }
        render();
      };
      for (const b of listEl.querySelectorAll('[data-plist]')) {
        b.onclick = () => { activeProfileList = b.dataset.plist; render(); };
      }
      return;
    }

    if (page === 'collections' && !activeCollection) {
      $('libraryTitle').textContent = tr('Коллекции');
      $('count').textContent = collections.length;
      listEl.onscroll = null;
      listEl.innerHTML = collections.length
        ? collections.map((c, idx) => `
          <div class="row" style="position:static" data-col="${idx}">
            <div class="meta"><div>${escapeHtml(c.name)}</div><small>${c.songs.length} треков</small></div>
            <span class="source-pill">${escapeHtml(c.source)}</span>
          </div>`).join('')
        : '<p style="padding:24px;color:var(--md-sys-color-on-surface-variant)">Коллекции не найдены.</p>';
      for (const el of listEl.querySelectorAll('[data-col]')) {
        el.onclick = () => { activeCollection = collections[Number(el.dataset.col)]; render(); };
      }
      return;
    }

    if (page === 'playlists' && !activePlaylist) {
      $('libraryTitle').textContent = tr('Плейлисты');
      $('count').textContent = playlists.length;
      listEl.onscroll = null;
      listEl.innerHTML = playlists.length
        ? playlists.map((p, idx) => `
          <div class="row" style="position:static" data-pl="${idx}">
            <div class="meta"><div>${escapeHtml(p.name)}</div><small>${p.songs.length} треков</small></div>
            <button class="pl-del" data-del="${idx}" title="Удалить плейлист">${icon('close')}</button>
          </div>`).join('')
        : '<p style="padding:24px;color:var(--md-sys-color-on-surface-variant)">Плейлистов пока нет. Нажмите + на треке, чтобы создать.</p>';
      for (const el of listEl.querySelectorAll('[data-pl]')) {
        el.onclick = (e) => {
          if (e.target.closest('.pl-del')) {
            playlists.splice(Number(e.target.closest('.pl-del').dataset.del), 1);
            localStorage.playlists = JSON.stringify(playlists);
            render();
            return;
          }
          activePlaylist = playlists[Number(el.dataset.pl)];
          render();
        };
      }
      return;
    }

    if (page === 'owc') {
      const bySet = new Map(all.filter((t) => t.setId).map((t) => [t.setId, t]));
      if (activeOwcYear === null) {
        $('libraryTitle').textContent = 'OWC';
        const years = [...new Set(owcRows.map((r) => r.year))].sort((a, b) => b - a);
        $('count').textContent = years.length;
        listEl.onscroll = null;
        const ext = (y) => (y <= 3 || y === 2014 || y === 2017 ? 'png' : 'jpg');
        listEl.innerHTML = `<div class="owc-grid">${years.map((y) => {
          const cnt = owcRows.filter((r) => r.year === y).length;
          return `<button class="owc-card" data-year="${y}">
            <div class="owc-banner"><img src="assets/owc/${y}.${ext(y)}" alt="OWC ${y}" loading="lazy"></div>
            <div class="owc-card-meta"><b>osu! World Cup ${y}</b><span>${cnt} карт</span></div>
          </button>`;
        }).join('')}</div>`;
        for (const card of listEl.querySelectorAll('[data-year]')) {
          card.onclick = () => {
            activeOwcYear = Number(card.dataset.year);
            const yearRows = owcRows.filter((r) => r.year === activeOwcYear);
            const stages = [...new Set(yearRows.map((r) => r.stage))];
            const mods = [...new Set(yearRows.map((r) => r.mod).filter(Boolean))];
            $('owcStage').innerHTML = `<option value="">${tr('Все этапы')}</option>${stages.map((s) => `<option value="${escapeHtml(s)}">${escapeHtml(s)}</option>`).join('')}`;
            $('owcMod').innerHTML = `<option value="">${tr('Все моды')}</option>${mods.map((m) => `<option value="${escapeHtml(m)}">${escapeHtml(m)}</option>`).join('')}`;
            render();
          };
        }
        return;
      }

      $('libraryTitle').textContent = `OWC ${activeOwcYear}`;
      const st = $('owcStage').value;
      const md = $('owcMod').value;
      const pool = owcRows.filter((r) =>
        r.year === activeOwcYear &&
        (!st || r.stage === st) &&
        (!md || r.mod === md) &&
        (!owcLocalOnly || bySet.has(r.setId)) &&
        (!q || `${r.artist} ${r.title} ${r.stage} ${r.mod}`.toLowerCase().includes(q))
      );
      $('count').textContent = pool.length;
      listEl.onscroll = null;
      const mapped = pool.map((r) => {
        const local = bySet.get(r.setId);
        return local
          ? { ...local, owcSlot: r.slot || r.mod || '', owcStage: r.stage }
          : {
              title: r.title,
              artist: r.artist,
              mapper: r.stage,
              setId: r.setId,
              source: 'превью',
              owcSlot: r.slot || r.mod || '',
              owcStage: r.stage,
              audio: `https://b.ppy.sh/preview/${r.setId}.mp3`,
              cover: `https://assets.ppy.sh/beatmaps/${r.setId}/covers/cover.jpg`
            };
      });
      shown = mapped;
      listEl.innerHTML = mapped.map((t, i) => `
        <div class="row ${current?.audio === t.audio ? 'selected' : ''}" style="position:static" data-owc="${i}">
          <span class="index">${escapeHtml(t.owcSlot)}</span>
          <div class="thumb">${t.cover ? `<img loading="lazy" src="${t.cover}" alt="">` : ''}</div>
          <div class="meta"><div>${escapeHtml(t.title)}</div><small>${escapeHtml(t.artist)} · ${escapeHtml(t.owcStage)}</small></div>
          <span class="source-pill">${t.source === 'превью' ? 'Превью' : 'На диске'}</span>
          ${t.setId ? `<button class="owc-web" data-set="${t.setId}" title="Открыть в osu!">${icon('site')}</button>` : ''}
        </div>`).join('');
      for (const el of listEl.querySelectorAll('[data-owc]')) {
        el.onclick = (e) => {
          const web = e.target.closest('.owc-web');
          if (web) {
            bridge.openExternal(`https://osu.ppy.sh/beatmapsets/${web.dataset.set}`);
            return;
          }
          queue = mapped;
          select(mapped[Number(el.dataset.owc)], true);
        };
      }
      return;
    }

    let base = all;
    let titleText = 'Библиотека';
    if (activeCollection) {
      const set = new Set(activeCollection.songs);
      base = all.filter((t) => set.has(t.audio));
      titleText = activeCollection.name;
    } else if (activePlaylist) {
      const set = new Set(activePlaylist.songs);
      base = all.filter((t) => set.has(t.audio));
      titleText = activePlaylist.name;
    } else {
      if (filter === 'fav') base = all.filter((t) => fav.has(trackKey(t)));
      else if (filter !== 'Все') base = all.filter((t) => t.source === filter);
    }

    if (q) {
      base = base.filter((t) => `${t.title} ${t.artist} ${t.mapper}`.toLowerCase().includes(q));
    }
    if (sortMode === 'az') {
      base = [...base].sort((a, b) => a.title.localeCompare(b.title));
    }
    renderTracks(base, titleText);
  }

  // Navigation Rail
  for (const btn of document.querySelectorAll('.rail-btn')) {
    btn.onclick = () => {
      for (const b of document.querySelectorAll('.rail-btn')) b.classList.remove('active');
      btn.classList.add('active');
      page = btn.dataset.page;
      activeCollection = null;
      activePlaylist = null;
      activeOwcYear = null;
      activeProfileList = null;
      render();
    };
  }
  $('backBtn').onclick = () => { activeCollection = null; activePlaylist = null; activeOwcYear = null; activeProfileList = null; render(); };
  $('owcStage').onchange = render;
  $('owcMod').onchange = render;
  $('owcLocalOnly').onclick = () => {
    owcLocalOnly = !owcLocalOnly;
    $('owcLocalOnly').classList.toggle('active', owcLocalOnly);
    $('owcLocalOnly').setAttribute('aria-pressed', String(owcLocalOnly));
    render();
  };
  $('playListBtn').onclick = () => { if (shown.length) { queue = shown; select(shown[0], true); } };

  for (const chip of document.querySelectorAll('#sources .chip')) {
    chip.onclick = () => {
      for (const c of document.querySelectorAll('#sources .chip')) c.classList.remove('active');
      chip.classList.add('active');
      filter = chip.dataset.filter;
      render();
    };
  }
  $('query').oninput = render;
  $('sortBtn').onclick = () => {
    sortMode = sortMode === 'new' ? 'az' : 'new';
    $('sortBtn').querySelector('span').textContent = sortMode === 'new' ? 'Новые' : 'А–Я';
    render();
  };

  // Dialogs & Window Controls
  for (const btn of document.querySelectorAll('dialog .exit')) {
    btn.onclick = () => btn.closest('dialog').close();
  }
  for (const btn of document.querySelectorAll('[data-win]')) {
    btn.onclick = () => bridge.windowCmd(btn.dataset.win);
  }
  $('miniBtn').onclick = () => bridge.windowCmd('mini');
  $('home').onclick = () => document.querySelector('.rail-btn[data-page="Все"]').click();
  $('settingsBtn').onclick = () => { renderRoots(); $('foldersDlg').showModal(); };
  $('appearanceBtn').onclick = () => $('prefsDlg').showModal();
  $('dockTheme').onclick = () => {
    const el = $('md3Light');
    el.checked = !el.checked;
    el.onchange?.();
  };
  $('online').onclick = () => $('previewDlg').showModal();

  window.addEventListener('beforeunload', () => bridge.discord(null));

  const langEl = $('langSelect');
  if (langEl) {
    langEl.value = language();
    langEl.onchange = () => {
      localStorage.lang = langEl.value;
      setLanguage(langEl.value);
      render();
    };
  }

  $('connectOsuSiteBtn').onclick = () => {
    $('connectDlg').close();
    bridge.osuLogin().catch(() => toast('Не удалось открыть окно входа'));
  };
  bridge.on('osu-logged-in', (prof) => {
    if (!prof) return;
    ownerProfile = prof;
    guestProfile = null;
    localStorage.omtrlProfile = JSON.stringify(prof);
    updateRailAvatar();
    render();
    toast(`Вы вошли как ${prof.username}`);
  });

  $('connectForm').onsubmit = async (e) => {
    e.preventDefault();
    $('connectMsg').textContent = 'Загружаем профиль…';
    try {
      const prof = await bridge.profile($('connectInput').value.trim());
      ownerProfile = prof;
      guestProfile = null;
      localStorage.omtrlProfile = JSON.stringify(prof);
      updateRailAvatar();
      $('connectDlg').close();
      $('connectMsg').textContent = '';
      render();
    } catch {
      $('connectMsg').textContent = 'Игрок не найден или нет сети.';
    }
  };
  $('connectGuestBtn').onclick = async () => {
    const val = $('connectInput').value.trim();
    if (!val) return;
    $('connectMsg').textContent = 'Загружаем…';
    try {
      guestProfile = await bridge.profile(val);
      $('connectDlg').close();
      $('connectMsg').textContent = '';
      render();
    } catch {
      $('connectMsg').textContent = 'Игрок не найден или нет сети.';
    }
  };

  $('discordToggle').checked = discordEnabled;
  $('discordToggle').onchange = () => {
    discordEnabled = $('discordToggle').checked;
    localStorage.discord = discordEnabled ? '1' : '0';
    syncPresence();
  };

  $('sleeve').onclick = () => {
    if (!current?.cover) return;
    $('wideCover').src = current.cover;
    $('saveCoverBtn').hidden = !current.rawCover;
    $('coverDlg').showModal();
  };
  $('saveCoverBtn').onclick = async () => {
    if (!current?.rawCover) return;
    const res = await bridge.saveCover(current.rawCover);
    if (res === 'saved') toast('Оригинал обложки сохранён');
  };

  function renderRoots() {
    const box = $('rootsList');
    box.innerHTML = roots.length
      ? roots.map((r, i) => `
        <div style="display:flex;align-items:center;justify-content:space-between;gap:8px;padding:8px 12px;border-radius:12px;background:var(--md-sys-color-surface-container)">
          <span style="overflow:hidden;text-overflow:ellipsis;font-size:13px">${escapeHtml(r)}</span>
          <button data-rm="${i}" style="width:28px;height:28px">${icon('close')}</button>
        </div>`).join('')
      : '<p>Папки не добавлены</p>';
    for (const btn of box.querySelectorAll('[data-rm]')) {
      btn.onclick = async () => {
        const res = await bridge.library(Number(btn.dataset.rm));
        applyLibrary(res);
        renderRoots();
      };
    }
  }

  $('addFolderBtn').onclick = async () => {
    const res = await bridge.library('add');
    if (res) { applyLibrary(res); renderRoots(); }
  };
  $('importBtn').onclick = async () => {
    const res = await bridge.importOsz();
    if (res) { applyLibrary(res); toast('Карта импортирована'); }
  };
  $('refreshBtn').onclick = async () => {
    toast('Обновляем библиотеку…');
    const res = await bridge.library('refresh');
    if (res) applyLibrary(res);
  };

  $('previewForm').onsubmit = async (e) => {
    e.preventDefault();
    $('previewMsg').textContent = 'Загружаем…';
    try {
      const track = await bridge.preview($('previewUrl').value.trim());
      if (!track) { $('previewMsg').textContent = 'Карта не найдена'; return; }
      $('previewDlg').close();
      $('previewMsg').textContent = '';
      select(track, true);
    } catch {
      $('previewMsg').textContent = 'Ошибка загрузки превью';
    }
  };

  // Playlists dialog
  $('saveTrack').onclick = () => {
    if (!current) return;
    $('songLabel').textContent = `${current.artist} — ${current.title}`;
    renderPlaylistChoices();
    $('playlistDlg').showModal();
  };
  function renderPlaylistChoices() {
    $('myLists').innerHTML = playlists.map((p, i) => `
      <button class="tonal-chip" style="justify-content:space-between;width:100%" data-pick="${i}">
        <span>${escapeHtml(p.name)}</span><span>${p.songs.length}</span>
      </button>`).join('');
    for (const btn of $('myLists').querySelectorAll('[data-pick]')) {
      btn.onclick = () => {
        const p = playlists[Number(btn.dataset.pick)];
        if (!p.songs.includes(current.audio)) p.songs.push(current.audio);
        localStorage.playlists = JSON.stringify(playlists);
        $('playlistDlg').close();
        toast(`Добавлено в «${p.name}»`);
      };
    }
  }
  $('newListForm').onsubmit = (e) => {
    e.preventDefault();
    const name = $('newListName').value.trim();
    if (!name) return;
    playlists.push({ name, songs: current ? [current.audio] : [] });
    localStorage.playlists = JSON.stringify(playlists);
    $('newListName').value = '';
    $('playlistDlg').close();
    toast(`Плейлист «${name}» создан`);
  };

  function applyLibrary(res) {
    if (!res) return;
    all = res.tracks || [];
    collections = res.collections || [];
    roots = res.roots || [];
    queue = all;
    render();
    if (!current && all.length) {
      select(all.find((t) => t.audio === localStorage.last) || all[0], false);
    }
  }

  // Tauri native events (tray, pill, shortcuts)
  bridge.on('player-action', (p) => {
    if (!p) return;
    if (p.id === 'play') $('play').click();
    if (p.id === 'prev') $('prev').click();
    if (p.id === 'next') $('next').click();
  });

  if ('mediaSession' in navigator) {
    navigator.mediaSession.setActionHandler('play', () => $('play').click());
    navigator.mediaSession.setActionHandler('pause', () => $('play').click());
    navigator.mediaSession.setActionHandler('previoustrack', () => $('prev').click());
    navigator.mediaSession.setActionHandler('nexttrack', () => $('next').click());
  }

  // Boot
  (async () => {
    bridge.catalogue().then((rows) => {
      owcRows = rows || [];
      if (page === 'owc') render();
    }).catch(() => {});
    const cached = await bridge.library('cache').catch(() => null);
    if (cached) applyLibrary(cached);
    const fresh = await bridge.library('refresh').catch(() => null);
    if (fresh) {
      applyLibrary(fresh);
      if (fresh.warnings?.length) {
        const w = fresh.warnings[0];
        if (w.includes('LAZER_REALM_MISSING') || w.includes('LAZER_NODE_MISSING')) {
          const isWin = navigator.userAgent.includes('Windows');
          const isMac = navigator.userAgent.includes('Mac');
          const cmd = isWin
            ? 'npm install --prefix %USERPROFILE% realm'
            : 'npm install --prefix ~ realm';
          const hint = w.includes('LAZER_NODE_MISSING')
            ? `Для osu!lazer нужен Node.js и realm. Установи Node.js (${isWin ? 'winget install OpenJS.NodeJS' : isMac ? 'brew install node' : 'pacman -S nodejs npm / apt install nodejs npm'}) и затем: ${cmd}`
            : `Для чтения osu!lazer установи realm: ${cmd}`;
          toast(hint, 15000);
        } else {
          toast(w, 10000);
        }
      }
    } else if (!cached) {
      applyLibrary({ tracks: [], collections: [], roots: [] });
    }
  })();
})();
