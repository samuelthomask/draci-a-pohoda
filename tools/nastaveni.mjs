// Vezme nastavení z hry a uloží je jako sady pro záložku Nastavení.
// node tools/nastaveni.mjs <složka hry>, pak znovu tools/pack.mjs
import fs from 'fs'; import path from 'path';
const game = process.argv[2], OUT = 'pack/nastaveni';
const lines = fs.readFileSync(path.join(game, 'options.txt'), 'utf8').split(/\r?\n/).filter(l => l.includes(':')).map(l => [l.slice(0, l.indexOf(':')), l.slice(l.indexOf(':') + 1)]);
const pick = f => Object.fromEntries(lines.filter(([k]) => f(k)));
const VIDEO = ['renderDistance', 'simulationDistance', 'entityDistanceScaling', 'graphicsMode', 'ao', 'particles', 'renderClouds', 'mipmapLevels', 'biomeBlendRadius', 'enableVsync', 'maxFps', 'entityShadows', 'prioritizeChunkUpdates'];
// Vlastní resource packy hráče ostatní nemají, zapínají se jen ty z packu.
const have = new Set(JSON.parse(fs.readFileSync('pack/pack.json')).items.map(i => i.path));
const packs = pick(k => /^(resourcePacks|incompatibleResourcePacks)$/.test(k));
for (const k in packs) packs[k] = JSON.stringify(JSON.parse(packs[k]).filter(p => !p.startsWith('file/') || have.has('resourcepacks/' + p.slice(5))))
  // Minecraft tyhle znaky zapisuje takhle, jinak by se sada tvářila jako nepoužitá.
  .replace(/[<>&=']/g, c => '\\u' + c.charCodeAt(0).toString(16).padStart(4, '0'));
const sets = [
  { id: 'gui', name: { cs: 'Plovoucí 3D menu', en: 'Floating 3D menus' }, text: { cs: 'Inventář, bedny i výroba se vznášejí v prostoru před tebou.', en: 'Inventory, chests and crafting float in the space in front of you.' }, files: ['spatial-gui.json5', 'spatial-gui/presets.json5', 'spatial-gui/profiles.json5'] },
  { id: 'klavesy', name: { cs: 'Klávesy', en: 'Key bindings' }, text: { cs: 'Všechny klávesy jako má Sam, i ty od modů.', en: 'All the keys the way Sam has them, mods included.' }, options: pick(k => k.startsWith('key_')) },
  { id: 'obraz', name: { cs: 'Obraz a výkon', en: 'Video and performance' }, text: { cs: `Dohled ${pick(k => k === 'renderDistance').renderDistance} chunků, bez mraků a bez omezení snímků.`, en: `View distance of ${pick(k => k === 'renderDistance').renderDistance} chunks, no clouds and no frame limit.` }, options: pick(k => VIDEO.includes(k)) },
  { id: 'packy', name: { cs: 'Zapnuté resource packy', en: 'Enabled resource packs' }, text: { cs: 'Zapne textury a 3D modely z packu ve správném pořadí.', en: 'Turns on the textures and 3D models of the pack in the right order.' }, options: packs },
  { id: 'letani', name: { cs: 'Naklánění při letu', en: 'Tilting in flight' }, text: { cs: 'S elytrami se nakláníš do zatáček.', en: 'With an elytra you bank into turns.' }, files: ['do_a_barrel_roll-client.json'] },
];
for (const s of sets) for (const f of s.files ?? []) { const to = path.join(OUT, 'config', f); fs.mkdirSync(path.dirname(to), { recursive: true }); fs.copyFileSync(path.join(game, 'config', f), to); }
fs.writeFileSync(OUT + '/sady.json', JSON.stringify(sets, null, 1));
console.log(sets.map(s => `${s.id}: ${s.files?.length ?? 0} souborů, ${Object.keys(s.options ?? {}).length} voleb`).join('\n'));
