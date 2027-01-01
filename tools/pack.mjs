// Z .mrpacku udělá pack/pack.json, který čte updater.
// node tools/pack.mjs <pack.mrpack rozbalený do složky> <verze> [soubor se změnami.json]
import fs from 'fs'; import path from 'path'; import crypto from 'crypto'; import { execFileSync } from 'child_process'; import { names, rebuild } from './zip.mjs';
const [dir, version, notesFile] = process.argv.slice(2);
if (!dir || !version) { console.error('node tools/pack.mjs <rozbalený mrpack> <verze> [zmeny.json]'); process.exit(1); }
const REPO = 'https://raw.githubusercontent.com/samuelthomask/draci-a-pohoda/main/pack/';
const OUT = 'pack/pack.json', H = { 'User-Agent': 'generic-client/1.0', 'Content-Type': 'application/json' };
// Licence těchto souborů dovoluje šíření, proto smí ležet v našem repozitáři.
const FREE = ['albinoicon-', 'alltheleaks-', 'bod-wingsuits-', 'bossintros-', 'configured-', 'crafttag', 'draci-opravy-'];
// Stejná verze od autora na Modrinthu, jen jinak zabalená.
const TWIN = { balm: 'balm', Clumps: 'clumps', Controlling: 'controlling', Searchables: 'searchables', caelus: 'caelus', corpse: 'corpse', kleeslabs: 'kleeslabs', 'sound-physics': 'sound-physics-remastered', 'trade-cycling': 'trade-cycling', 'fabric-api': 'forgified-fabric-api', GlitchCore: 'glitchcore' };
// Hezčí jména tam, kde je jinak vidět jen název souboru.
const NAMES = { UniversalDragonColors: 'Universal Dragon Colors', berksheepmod: 'Berkian Sheep', betterfpsdist: 'Better FPS Distance', CraftableSaddle: 'Craftable Saddle', cupboard: 'Cupboard', dogs_guard_the_herds: 'Dogs Guard the Herds', dragonbond: 'Dragon Bond', fastasyncworldsave: 'Fast Async World Save', GeneticsEditor: 'Dragon Genetics Editor', gpumemleakfix: 'GPU Memory Leak Fix', chunksending: 'Chunk Sending', loreandexpeditions: 'Lore and Expeditions', memorysettings: 'Memory Settings', morealbinos: 'More Albinos', recipeessentials: 'Recipe Essentials', smoothchunk: 'Smooth Chunk Save', structureessentials: 'Structure Essentials', travelers_lantern: "Traveler's Lantern", '3d-item-model': '3D Item Models', emissive_vanilla: 'Emissive Vanilla', Better_Wolves: 'Better Wolves', "Hellim's": "Hellim's 3D Doors & Trapdoors", HTTYD: 'HTTYD Themed HUD', albinoicon: 'Albino Icon', alltheleaks: 'All The Leaks', 'bod-wingsuits': 'Book of Dragons Wingsuits', bossintros: 'Boss Intros', configured: 'Configured', crafttag: 'Craftable Name Tag' };
// Mody, které jsou jen na CurseForge: číslo souboru z adresy stránky .../files/<číslo>.
const CURSE = JSON.parse(fs.readFileSync('tools/curseforge.json'));
const DIRS = ['mods', 'resourcepacks', 'shaderpacks', 'datapacks', 'BODGeneticsPacks'];
const get = async (u, o) => { const r = await fetch(u, { headers: H, ...o }); if (!r.ok) throw new Error(r.status + ' ' + u); return r.json(); };
const sha512 = b => crypto.createHash('sha512').update(b).digest('hex');
const fetchFile = async u => { const c = path.join('.cache', sha512(u).slice(0, 24)); if (!fs.existsSync(c)) { const r = await fetch(u, { headers: H }); if (!r.ok) throw new Error(r.status + ' ' + u); fs.mkdirSync('.cache', { recursive: true }); fs.writeFileSync(c, Buffer.from(await r.arrayBuffer())); } return fs.readFileSync(c); };
const chunk = (a, n) => a.length ? [a.slice(0, n), ...chunk(a.slice(n), n)] : [];

const index = JSON.parse(fs.readFileSync(path.join(dir, 'modrinth.index.json')));
const old = fs.existsSync(OUT) ? JSON.parse(fs.readFileSync(OUT)) : null;
const items = index.files.filter(f => f.env?.client !== 'unsupported').map(f => ({
  id: f.downloads[0].match(/\/data\/(\w+)\//)[1], path: f.path, size: f.fileSize, sha512: f.hashes.sha512, url: f.downloads[0] }));

for (const d of DIRS) for (const n of fs.existsSync(path.join(dir, 'overrides', d)) ? fs.readdirSync(path.join(dir, 'overrides', d)) : []) {
  const b = fs.readFileSync(path.join(dir, 'overrides', d, n)), p = `${d}/${n}`;
  const base = n.replace(/\.(jar|zip)$/, ''), name = base.replace(/[-_]?(forge|mc)?[-_]?v?\d.*$/i, '') || base;
  const it = { id: `${d}:${name}`, path: p, size: b.length, sha512: sha512(b) };
  const twin = Object.keys(TWIN).find(k => n.startsWith(k));
  if (twin) {
    const f = (await get(`https://api.modrinth.com/v2/project/${TWIN[twin]}/version?game_versions=["1.20.1"]`)).flatMap(v => v.files).find(f => f.filename === n);
    if (f) { it.id = f.url.match(/\/data\/(\w+)\//)[1]; if (f.hashes.sha512 !== it.sha512) it.accept = [it.sha512]; it.sha512 = f.hashes.sha512; it.size = f.size; it.url = f.url; }
  } else if (CURSE[n]) {
    const { id, page, byHand, edited, url = `https://edge.forgecdn.net/files/${Math.floor(id / 1000)}/${id % 1000}/${encodeURIComponent(n)}` } = CURSE[n]; it.page = page;
    if (edited) {
      // Náš balíček je originál bez několika souborů. Hráč si stáhne originál a updater ho upraví stejně.
      const raw = await fetchFile(url), keep = new Set(names(b)), drop = names(raw).filter(f => !f.endsWith('/') && !keep.has(f)), made = rebuild(raw, drop);
      it.accept = [it.sha512]; it.make = { url, size: raw.length, sha512: sha512(raw), drop }; it.size = made.length; it.sha512 = sha512(made); // odkaz je jen v make, updater 1.1 by ho neuměl upravit
    } else if (!byHand) it.url = url; // byHand: autor nedovolil stahování cizími programy
  } else if (FREE.some(k => n.startsWith(k))) {
    fs.mkdirSync('pack/files/' + d, { recursive: true }); fs.writeFileSync(`pack/files/${p}`, b); it.url = REPO + 'files/' + p.split('/').map(encodeURIComponent).join('/');
  }
  it.page ??= 'https://www.curseforge.com/minecraft/search?search=' + encodeURIComponent(name.replace(/§./g, '').replace(/[-_]/g, ' '));
  items.push(it);
}

const info = {};
for (const c of chunk(items.filter(i => /^\w{8}$/.test(i.id)).map(i => i.id), 100))
  for (const p of await get('https://api.modrinth.com/v2/projects?ids=' + encodeURIComponent(JSON.stringify(c)))) info[p.id] = p;
for (const i of items) {
  const p = info[i.id];
  i.name = p?.title ?? Object.entries(NAMES).find(([k]) => i.path.split('/').pop().includes(k))?.[1] ?? i.id.split(':').pop().replace(/§./g, '').replace(/[-_]/g, ' ').trim();
  if (p?.icon_url) i.icon = p.icon_url;
  if (p) i.page = 'https://modrinth.com/project/' + p.slug;
}

// Jeden projekt může mít v packu víc souborů, id proto musí být jedinečné.
const seen = {}; for (const i of items) { seen[i.id] = (seen[i.id] ?? 0) + 1; if (seen[i.id] > 1) i.id += '#' + seen[i.id]; }
// Co správce změnil přes katalog v aplikaci, má přednost před složkou.
const dropped = old?.dropped ?? [], byHand = (old?.items ?? []).filter(o => o.catalog);
items.splice(0, items.length, ...items.filter(i => !dropped.includes(i.id) && !byHand.some(o => o.id === i.id)), ...byHand);
const removed = new Set(old?.removed ?? []);
if (old) {
  for (const i of items) { const o = old.items.find(o => o.id === i.id); if (o) { const r = new Set([...(o.replaces ?? []), ...(o.path !== i.path ? [o.path] : [])]); r.delete(i.path); if (r.size) i.replaces = [...r]; } }
  for (const o of old.items) if (!items.some(i => i.id === o.id)) [o.path, ...(o.replaces ?? [])].forEach(p => removed.add(p));
  for (const i of items) removed.delete(i.path);
}
// Nastavení: co leží v pack/files/config, to se rozešle. Hráčovy vlastní úpravy pozná updater podle otisků v "old".
const BASE = 'tools/zaklad.json';
if (!fs.existsSync(BASE)) {
  const m = {}; for (const f of fs.readdirSync(path.join(dir, 'overrides/config'), { recursive: true })) { const q = path.join(dir, 'overrides/config', f); if (fs.statSync(q).isFile()) m['config/' + f.replaceAll('\\', '/')] = sha512(fs.readFileSync(q)); }
  fs.writeFileSync(BASE, JSON.stringify(m, null, 1));
}
const baseline = JSON.parse(fs.readFileSync(BASE)), cfg = 'pack/files/config';
const configs = !fs.existsSync(cfg) ? [] : fs.readdirSync(cfg, { recursive: true }).filter(f => fs.statSync(path.join(cfg, f)).isFile()).map(f => {
  const p = 'config/' + f.replaceAll('\\', '/'), b = fs.readFileSync(path.join(cfg, f)), h = sha512(b), o = old?.configs.find(c => c.path === p);
  return { id: p, name: p.split('/').pop(), path: p, size: b.length, sha512: h, url: REPO + 'files/' + p.split('/').map(encodeURIComponent).join('/'), old: [...new Set([baseline[p], ...(o?.old ?? []), o?.sha512])].filter(x => x && x !== h) };
});
// Sady pro záložku Nastavení, vyrábí je tools/nastaveni.mjs.
const presets = JSON.parse(fs.readFileSync('pack/nastaveni/sady.json')).map(s => ({ ...s, files: (s.files ?? []).map(f => { const b = fs.readFileSync('pack/nastaveni/config/' + f); return { id: f, name: f, path: 'config/' + f, size: b.length, sha512: sha512(b), url: REPO + 'nastaveni/config/' + f }; }) }));
// Instalace od nuly: naše nastavení, obrázky z původního packu, prázdná instance pro Modrinth App, Forge a Java.
const WOB = 'https://edge.forgecdn.net/files/10041/450/Wings-of-Berk-Terralith.zip', TAR = 'C:/Windows/System32/tar.exe', SKIP = /quickskin|user_variables/;
const asset = async (url, name) => { const b = await fetchFile(url); return { id: name, name, path: 'config/' + name, size: b.length, sha512: sha512(b), url }; };
const own = async (file) => { const b = fs.readFileSync('pack/' + file); return { id: file, name: file, path: 'config/' + file, size: b.length, sha512: sha512(b), url: REPO + file }; };
await fetchFile(WOB); const tmp = '.cache/wob', wobZip = path.join('.cache', sha512(WOB).slice(0, 24));
if (!fs.existsSync(tmp)) { fs.mkdirSync(tmp); execFileSync(TAR, ['-xf', wobZip, '-C', tmp, 'overrides/config']); }
const over = path.join(dir, 'overrides'), all = fs.readdirSync(path.join(over, 'config'), { recursive: true }).map(f => 'config/' + f.replaceAll('\\', '/')).filter(f => fs.statSync(path.join(over, f)).isFile() && !SKIP.test(f));
const theirs = all.filter(f => { const q = path.join(tmp, 'overrides', f); return fs.existsSync(q) && fs.readFileSync(q).equals(fs.readFileSync(path.join(over, f))); }), ours = all.filter(f => !theirs.includes(f));
const stage = '.cache/zaklad'; fs.rmSync(stage, { recursive: true, force: true });
for (const f of [...ours, 'options.txt']) { fs.mkdirSync(path.dirname(path.join(stage, f)), { recursive: true }); fs.copyFileSync(path.join(over, f), path.join(stage, f)); fs.utimesSync(path.join(stage, f), 1e9, 1e9); }
execFileSync(TAR, ['-a', '-cf', 'pack/zaklad.zip', '-C', stage, 'config', 'options.txt']);
const starter = '.cache/instance', forge = index.dependencies.forge, mc = index.dependencies.minecraft; fs.rmSync(starter, { recursive: true, force: true }); fs.mkdirSync(starter + '/overrides/.draci-updater', { recursive: true });
fs.writeFileSync(starter + '/overrides/.draci-updater/novy', 'novy'); fs.writeFileSync(starter + '/modrinth.index.json', JSON.stringify({ formatVersion: 1, game: 'minecraft', versionId: version, name: 'Draci a pohoda', files: [], dependencies: { minecraft: mc, forge } }));
execFileSync(TAR, ['-a', '-cf', path.resolve('pack/instance.zip'), '-C', starter, 'modrinth.index.json', 'overrides']);
const fresh = {
  archives: [{ ...await own('zaklad.zip'), strip: '', paths: [] }, { ...await asset(WOB, 'wings-of-berk.zip'), strip: 'overrides/', paths: theirs }],
  starter: await own('instance.zip'),
  installer: await asset(`https://maven.minecraftforge.net/net/minecraftforge/forge/${mc}-${forge}/forge-${mc}-${forge}-installer.jar`, 'forge.jar'),
  java: await asset('https://github.com/adoptium/temurin17-binaries/releases/download/jdk-17.0.21.1%2B2/OpenJDK17U-jre_x64_windows_hotspot_17.0.21.1_2.zip', 'java.zip'),
};
console.log(`nastavení: naše ${ours.length}, z Wings of Berk ${theirs.length}`);
items.sort((a, b) => a.path.split('/')[0].localeCompare(b.path.split('/')[0]) || a.name.localeCompare(b.name));
const notes = notesFile ? JSON.parse(fs.readFileSync(notesFile)) : { cs: [], en: [] };
const history = [{ version, date: new Date().toISOString().slice(0, 10), ...notes }, ...(old?.history ?? []).filter(h => h.version !== version)];
fs.writeFileSync(OUT, JSON.stringify({ format: 1, name: 'Draci a pohoda', version, minecraft: index.dependencies.minecraft, forge: index.dependencies.forge,
  app: old.app, history, items, configs, presets, fresh, removed: [...removed], dropped }, null, 1));
console.log(`${version}: ${items.length} souborů, bez odkazu ${items.filter(i => !i.url).length}, odebrané ${removed.size}`);
