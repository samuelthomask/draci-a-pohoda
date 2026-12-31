// Sestaví aplikaci a zabalí ji do instalátoru: node tools/sestav.mjs
import { execFileSync, execSync } from 'child_process'; import fs from 'fs';
const { version } = JSON.parse(fs.readFileSync('src-tauri/tauri.conf.json'));
execSync(`${process.env.TAURI ?? 'npx @tauri-apps/cli'} build --no-bundle`, { stdio: 'inherit' });
// makensis.exe z NSIS 3: z proměnné MAKENSIS, nebo ten, který si stáhla Tauri.
execFileSync(process.env.MAKENSIS ?? `${process.env.LOCALAPPDATA}/tauri/NSIS-3.13/Bin/makensis.exe`, ['/V2', '/INPUTCHARSET', 'UTF8', `/DVERZE=${version}`, 'instalator.nsi'], { stdio: 'inherit' });
