const fs = require('node:fs');
const path = require('node:path');
const os = require('node:os');

const root = process.argv[2];
const realmMod = process.argv[3];
if (!root || !realmMod) process.exit(1);

const Realm = require(realmMod);
const temp = fs.mkdtempSync(path.join(os.tmpdir(), 'omtrl-lazer-'));
let db;
try {
  const file = path.join(temp, 'client.realm');
  fs.copyFileSync(path.join(root, 'client.realm'), file);
  db = new Realm({ path: file, readOnly: true });

  const tracks = [];
  const rawCols = [];
  if (db.schema.some((s) => s.name === 'BeatmapCollection')) {
    for (const c of db.objects('BeatmapCollection')) {
      if (c.DeletePending) continue;
      rawCols.push({
        id: c.ID?.toString() || c.Name,
        name: c.Name,
        hashes: Array.from(c.BeatmapMD5Hashes || []).map((h) => String(h).toLowerCase())
      });
    }
  }

  const hashToAudio = new Map();
  const type = db.schema.some((s) => s.name === 'BeatmapSet') ? 'BeatmapSet' : 'BeatmapSetInfo';
  for (const set of db.objects(type)) {
    if (set.DeletePending) continue;
    const added = Number(set.DateAdded) || 0;
    const wanted = new Map();
    for (const beat of set.Beatmaps) {
      const m = beat.Metadata;
      const key = m?.AudioFile?.toLowerCase();
      if (!key) continue;
      if (wanted.has(key)) {
        wanted.get(key).hashes.push(beat.MD5Hash, beat.OnlineMD5Hash);
        continue;
      }
      const h = beat.Hash;
      const mapPath = /^[a-f0-9]{64}$/i.test(h) ? path.join(root, 'files', h[0], h.slice(0, 2), h) : null;
      wanted.set(key, {
        setId: set.OnlineID > 0 ? set.OnlineID : null,
        mapId: beat.OnlineID > 0 ? beat.OnlineID : null,
        artist: m.Artist || 'Unknown Artist',
        title: m.Title || 'Untitled',
        mapper: m.Author?.Username || '',
        source: 'lazer',
        added,
        map: mapPath,
        image: m.BackgroundFile?.toLowerCase() || null,
        hashes: [beat.MD5Hash, beat.OnlineMD5Hash]
      });
    }

    const files = new Map();
    for (const item of set.Files) {
      const name = item.Filename.toLowerCase();
      const h = item.File?.Hash;
      if (!/^[a-f0-9]{64}$/i.test(h)) continue;
      files.set(name, path.join(root, 'files', h[0], h.slice(0, 2), h));
    }

    for (const [key, entry] of wanted) {
      const audio = files.get(key);
      if (!audio || !fs.existsSync(audio)) continue;
      for (const h of entry.hashes) {
        if (h) hashToAudio.set(String(h).toLowerCase(), audio);
      }
      tracks.push({
        audio,
        cover: entry.image ? files.get(entry.image) || null : null,
        setId: entry.setId,
        mapId: entry.mapId,
        artist: entry.artist,
        title: entry.title,
        mapper: entry.mapper,
        source: 'lazer',
        added: entry.added,
        map: entry.map
      });
    }
  }

  const collections = rawCols.map((c) => {
    const songs = [];
    const seen = new Set();
    let missing = 0;
    for (const h of c.hashes) {
      const a = hashToAudio.get(h);
      if (a) {
        if (!seen.has(a)) { seen.add(a); songs.push(a); }
      } else missing++;
    }
    return {
      id: `lazer:${root}:${c.id}`,
      name: c.name,
      source: 'lazer',
      count: c.hashes.length,
      missing,
      songs
    };
  });

  process.stdout.write(JSON.stringify({ tracks, collections }), () => process.exit(0));
} finally {
  try { db?.close(); } catch {}
  try { fs.rmSync(temp, { recursive: true, force: true }); } catch {}
}
