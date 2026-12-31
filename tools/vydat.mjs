// Vydá sestavený updater a zapíše ho do pack.json, aby se aplikace uměla aktualizovat sama: node tools/vydat.mjs <poznámky.md>
import { execFileSync } from 'child_process'; import crypto from 'crypto'; import fs from 'fs';
const { version } = JSON.parse(fs.readFileSync('src-tauri/tauri.conf.json')), REPO = 'samuelthomask/draci-a-pohoda', name = 'Draci-a-pohoda-instalace.exe';
fs.copyFileSync('Draci a pohoda - instalace.exe', name);
execFileSync('gh', ['release', 'create', 'v' + version, name, '-R', REPO, '--title', 'Updater ' + version, '--notes-file', process.argv[2]], { stdio: 'inherit' });
const b = fs.readFileSync(name), pack = JSON.parse(fs.readFileSync('pack/pack.json')), web = `https://github.com/${REPO}/releases/`;
pack.app = { version, url: web + 'latest', file: { id: 'updater', name: 'Updater', path: 'config/' + name, size: b.length, sha512: crypto.createHash('sha512').update(b).digest('hex'), url: `${web}download/v${version}/${name}` } };
fs.writeFileSync('pack/pack.json', JSON.stringify(pack, null, 1)); fs.rmSync(name);
console.log('Hotovo, teď nahraj pack/pack.json.');
