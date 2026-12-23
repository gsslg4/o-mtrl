# o!mtrl

material design 3 expressive music player for your local **osu!stable** and **osu!lazer** beatmaps on windows & linux — built with **rust + tauri v2** (no electron).

## features

- **material design 3 expressive (md3e) ui**
  - **material you** dynamic palette extracted from the current beatmap cover art (60fps smooth transitions + monochrome mode for b&w covers)
  - light & dark themes
  - morphing cover art (rounded square ↔ 12-petal md3e shape on pause) and morphing play/pause fab
  - animated **wavy** progress slider
- **dual library integration**
  - **osu!stable**: fast parallel scanner (`songs/` + `collection.db` binary parser)
  - **osu!lazer**: reads `client.realm` beatmapsets & collections
  - switch between `all`, `stable`, `lazer`, and `favorites`, plus `.osz` import and osu! link previews
- **owc (osu! world cup)**
  - browse tournament pools by year (`2013`–`2026`), stage, and mod, with local playback or online preview
- **mini player**
  - compact always-on-top md3e floating card with speed toggle (`1× / dt / nc / ht`), slide-out volume slider, and mouse wheel volume control
- **osu! account & listening stats**
  - sign in via built-in `osu.ppy.sh` webview or look up any player's favorites and most played beatmaps
  - local listening time, 7-day activity chart, favorite mod, and top tracks
- **nightcore drums & speed mods**
  - `ht` (0.75×), `1×`, `dt` (1.5×), and `nc` (1.5× with pitch shift and beatmap timing-point drums)
- **discord rich presence**
  - native windows named pipe & unix/linux ipc socket rpc (including flatpak, snap, and vesktop) with track title, artist, cover art, and live timestamps
- **media keys**
  - os media session integration for hardware media keys and system media controls
- **localization**
  - русский, english, 日本語

## build from source

requirements:
- [rust](https://rustup.rs/)
- [node.js](https://nodejs.org/) (v20+)
- windows: microsoft edge webview2 (pre-installed on windows 11)
- linux (debian/ubuntu): `libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf libssl-dev libgtk-3-dev`
- macos: xcode command line tools (`xcode-select --install`)

```powershell
npm install
npm run dev     # run in development mode
npm run build   # build release executable & installer
```

## credits

- inspired by [osu!wave](https://github.com/tohrumeow/osu-wave) by [tohrumeow](https://osu.ppy.sh/users/12764986) (mit)
- owc catalogue data from [osu! wiki](https://osu.ppy.sh/wiki/en/Tournaments/OWC) (cc by-nc 4.0)
