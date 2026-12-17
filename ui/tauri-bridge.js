// Tauri v2 bridge exposing native Rust backend to the MD3E UI
(() => {
  const { invoke, convertFileSrc } = window.__TAURI__.core;
  const { listen } = window.__TAURI__.event;

  let localMediaPort = 0;
  if (navigator.userAgent.includes('Linux')) {
    invoke('media_port').then((p) => { localMediaPort = p || 0; }).catch(() => {});
  }

  function toAssetUrl(path) {
    if (!path) return '';
    if (path.startsWith('http://') || path.startsWith('https://') || path.startsWith('asset://')) {
      return path;
    }
    if (localMediaPort) {
      return `http://127.0.0.1:${localMediaPort}/?p=${encodeURIComponent(path)}`;
    }
    return convertFileSrc(path);
  }

  function mapLibrary(res) {
    if (!res) return null;
    const pathMap = new Map();
    const tracks = (res.tracks || []).map((t) => {
      const audioUrl = toAssetUrl(t.audio);
      pathMap.set(audioUrl, t.audio);
      return {
        ...t,
        rawAudio: t.audio,
        rawCover: t.cover || null,
        audio: audioUrl,
        cover: t.cover ? toAssetUrl(t.cover) : null
      };
    });
    const collections = (res.collections || []).map((c) => ({
      ...c,
      songs: (c.songs || []).map((s) => toAssetUrl(s))
    }));
    return { ...res, tracks, collections, pathMap };
  }

  window.tauriBridge = {
    toAssetUrl,
    async library(action) {
      if (action === 'cache') {
        return mapLibrary(await invoke('library_cache'));
      }
      if (action === 'add') {
        return mapLibrary(await invoke('library_add_folder'));
      }
      if (typeof action === 'number') {
        return mapLibrary(await invoke('library_remove_folder', { index: action }));
      }
      return mapLibrary(await invoke('library_refresh'));
    },
    async importOsz() {
      return mapLibrary(await invoke('import_osz'));
    },
    catalogue() {
      return invoke('owc_catalogue');
    },
    openDownloads() {
      return invoke('open_downloads');
    },
    openExternal(url) {
      return invoke('open_external', { url });
    },
    preview(id) {
      return invoke('preview_beatmap', { id });
    },
    profile(key) {
      return invoke('profile_connect', { key });
    },
    osuLogin() {
      return invoke('osu_site_login');
    },
    saveCover(rawPath) {
      return invoke('save_cover', { src: rawPath });
    },
    discord(track) {
      return invoke('discord_update', { track });
    },
    windowCmd(cmd) {
      return invoke('window_cmd', { cmd });
    },
    statusSync(payload) {
      return invoke('status_sync', { payload });
    },
    pillAction(id, value = null) {
      return invoke('pill_action', { id, value });
    },
    on(event, handler) {
      return listen(event, (e) => handler(e.payload));
    }
  };
})();
