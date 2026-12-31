import texts from './texty.js';
import { render, W, H } from './scena.js';

const { invoke } = window.__TAURI__.core, { listen } = window.__TAURI__.event;
const $ = s => document.querySelector(s);
const APP = '1.0.0';
let set = {}, lang = 'cs', pack = null, steps = [], tab = 'zmeny', mode = 'loading', prog = null, finished = false, found = [], error = null, setup = null, group = 'mods';
const T = () => texts[lang];

const el = (tag, props = {}, ...kids) => { const e = Object.assign(document.createElement(tag), props); e.append(...kids.filter(k => k != null)); return e; };
const file = p => p.split('/').pop().replace(/\.disabled$/, '');
const save = () => invoke('save', { settings: set }).catch(showError);
// Barvy draků jsou datapack, jen je mod chce mít i ve vlastní složce.
const kindOf = p => p.startsWith('BODGeneticsPacks/') ? 'datapacks' : p.split('/')[0];
const GROUPS = ['mods', 'resourcepacks', 'shaderpacks', 'datapacks', 'config'];
/** Rozdělí řádky pod nadpisy podle druhu. */
const grouped = (list, make) => GROUPS.flatMap(g => { const l = list.filter(x => kindOf(x.path) === g); return l.length ? [el('h2', { className: 'druh', textContent: T().groups[g] }), ...l.map(make)] : []; });
const mb = n => (n / 1048576).toFixed(n < 1e7 ? 1 : 0).replace('.', lang === 'cs' ? ',' : '.');
const doable = () => steps.filter(s => s.kind !== 'manual');

function showError(e) { error = e; if (e) mode = mode === 'working' || mode === 'checking' ? 'ready' : mode; draw(); }

function row(name, sub, icon, cls, side) {
  const pic = icon ? el('img', { src: icon, alt: '', loading: 'lazy' }) : el('i', { textContent: name[0].toUpperCase() });
  pic.onerror = () => pic.replaceWith(el('i', { textContent: name[0].toUpperCase() }));
  return el('div', { className: 'radek ' + cls }, pic, el('div', {}, el('strong', { textContent: name }), el('small', { textContent: sub, title: sub })), side);
}
const link = (text, url) => el('button', { className: 'odkaz', textContent: text, onclick: () => invoke('open', { target: url }) });
const release = r => el('article', { className: 'verze' }, el('h3', { textContent: r.version }, el('time', { textContent: new Date(r.date).toLocaleDateString(lang) })), notes(r));
const notes = r => el('ul', {}, ...(r[lang]?.length ? r[lang] : r.cs).map(t => el('li', { textContent: t })));

function panel() {
  const t = T(), icons = Object.fromEntries((pack?.items ?? []).map(i => [i.id, i.icon])), box = $('#panel');
  if (tab === 'novinky') return box.replaceChildren(...pack.history.map(release));
  if (tab === 'mody') {
    const q = $('#hledat').value.toLowerCase();
    const list = pack.items.filter(i => kindOf(i.path) === group && (i.name + i.path).toLowerCase().includes(q));
    return box.replaceChildren(...list.length ? [] : [el('p', { className: 'prazdno', textContent: t.nothing })], ...list.map(i => row(i.name, file(i.path), i.icon, '', i.page ? link(t.page, i.page) : null)));
  }
  if (!steps.length) return box.replaceChildren(el('div', { className: 'prazdno' }, el('h2', { textContent: finished ? t.doneTitle : t.emptyTitle }), el('p', { textContent: t.emptyText })));
  const word = { add: t.add, update: t.upd, remove: t.remove, config: t.config, manual: t.manual }, manual = steps.filter(s => s.kind === 'manual');
  const line = s => row(s.name, file(s.kind === 'remove' ? s.from[0] : s.path) + (s.kind === 'update' && file(s.from[0]) !== file(s.path) ? `, ${t.was} ${file(s.from[0])}` : ''), icons[s.id], s.kind,
      s.kind === 'manual' ? link(t.openPage, s.page) : el('em', { textContent: word[s.kind] }));
  box.replaceChildren(
    ...(manual.length ? [el('div', { className: 'prazdno', style: 'padding:14px 0' }, el('h2', { textContent: t.onlyManualTitle(manual.length) }), el('p', { textContent: t.manualText }))] : []),
    ...manual.map(line), ...grouped(doable(), line));
}

function draw() {
  const t = T(), n = doable().length, installing = mode.startsWith('setup');
  document.documentElement.lang = lang;
  document.querySelectorAll('[data-t]').forEach(e => e.textContent = t[e.dataset.t]);
  document.querySelectorAll('[data-lang]').forEach(b => b.setAttribute('aria-pressed', b.dataset.lang === lang));
  $('#hledat').placeholder = t.search; $('#hledat').ariaLabel = t.search;
  $('#vyber').hidden = mode !== 'choose'; $('#obsah').hidden = mode === 'choose' || !pack || mode === 'loading' || mode === 'checking' || mode.startsWith('setup'); $('footer').hidden = mode === 'choose' || installing; $('#instalace').hidden = !installing;
  if (installing) drawSetup();
  $('#stav').textContent = { setup: t.setupStatus, setupBusy: t.setupStatus, setupDone: t.setupStatus, loading: t.loading, checking: t.checking, choose: t.choose, offline: t.offlineShort, working: prog ? (prog.files === prog.count ? t.swapping : t.working(prog.files, prog.count, mb(prog.done), mb(prog.total))) : t.loading, ready: n ? t.ready(pack?.version) : steps.length ? '' : t.current(pack?.version) }[mode];
  $('#chyba').hidden = !error; if (error) $('#chyba').textContent = `${t.err[error.code] ?? error} ${['hash', 'restore', 'disk'].includes(error.code) ? error.detail : ''}`;
  const act = $('#akce');
  act.textContent = mode === 'working' ? t.stop : n && mode === 'ready' ? t.update : steps.length || mode === 'offline' || error ? t.again : mode === 'ready' ? t.upToDate : t.checking;
  act.disabled = ['loading', 'checking'].includes(mode) || (mode === 'working' && prog?.files === prog?.count && !!prog) || (mode === 'ready' && !steps.length && !error);
  $('#zmenit').hidden = mode === 'working'; $('#slozka').textContent = set.folder ?? ''; $('#slozka').title = set.folder ?? '';
  $('#prubeh').hidden = mode !== 'working'; $('#lista').style.transform = `scaleX(${prog?.total ? prog.done / prog.total : 0})`;
  $('#pocet').textContent = steps.length || '';
  document.querySelectorAll('[data-tab]').forEach(b => b.setAttribute('aria-selected', b.dataset.tab === tab)); $('#hledat').hidden = $('#druhy').hidden = tab !== 'mody';
  if (pack) $('#druhy').replaceChildren(...GROUPS.filter(g => g !== 'config').map(g => { const b = el('button', { textContent: `${t.groups[g]} ${pack.items.filter(i => kindOf(i.path) === g).length}`, onclick: () => { group = g; draw(); $('#panel').scrollTop = 0; $('#druhy [aria-pressed=true]').focus(); } }); b.setAttribute('aria-pressed', g === group); return b; }));
  if (mode === 'choose') $('#nalezene').replaceChildren(...(found.length ? found.map(f => el('li', {}, el('button', { onclick: () => use(f.path) }, el('strong', { textContent: f.name }), el('small', { textContent: `${f.launcher}, ${t.modsHere(f.mods)}` }), el('small', { textContent: f.path })))) : [el('li', { textContent: t.noneFound })]));
  if (!$('#obsah').hidden) panel();
}

function drawSetup() {
  const t = T(), done = mode === 'setupDone', busy = mode === 'setupBusy';
  $('#i-nadpis').textContent = done ? t.setupDone : t.setupTitle; $('#i-text').textContent = done ? t.setupDoneText : t.setupText;
  $('#i-volby').hidden = done; $('#i-slozka').textContent = $('#i-slozka').title = setup.dir;
  $('#i-zmenit').disabled = $('#i-plocha').disabled = $('#i-akce').disabled = busy;
  $('#i-akce').textContent = done ? t.setupLaunch : busy ? t.setupBusy : t.setupGo;
}
$('#i-zmenit').onclick = async () => { const d = await invoke('setup_pick'); if (d) setup.dir = d; draw(); };
$('#i-akce').onclick = async () => {
  if (mode === 'setupDone') return invoke('setup_launch', { dir: setup.dir });
  mode = 'setupBusy'; error = null; draw();
  try { await invoke('setup_run', { dir: setup.dir, desktop: $('#i-plocha').checked }); mode = 'setupDone'; } catch (e) { mode = 'setup'; error = e; }
  draw(); $('#i-akce').focus();
};

async function choose() {
  error = null; mode = 'choose'; draw();
  found = await invoke('find').catch(() => []); draw();
}
async function use(folder) { set.folder = folder; await save(); await check(); }

async function check() {
  mode = 'checking'; error = null; draw();
  try { steps = await invoke('check', { folder: set.folder }); mode = 'ready'; draw(); }
  catch (e) { steps = []; if (['nofolder', 'otherpack'].includes(e.code)) { await choose(); } showError(e); }
}

async function start() {
  mode = 'loading'; error = null; draw();
  try { pack = await invoke('fetch'); } catch (e) { mode = 'offline'; return showError(e); }
  if (!set.folder) return choose();
  await check();
  if (mode === 'ready' && doable().length && !finished) ask();
  else if (mode === 'ready' && newer(pack.app.version, APP)) { error = null; $('#stav').append(' ', T().appNew, ' ', link(T().download, pack.app.url)); }
}
const newer = (a, b) => { const [x, y] = [a, b].map(v => v.split('.').map(Number)); for (let i = 0; i < 3; i++) if (x[i] !== y[i]) return x[i] > y[i]; return false; };

/** Okno „je tu nová verze“ ukáže novinky od verze, kterou hráč naposledy instaloval. */
function ask() {
  const t = T(), at = pack.history.findIndex(h => h.version === set.seen), news = pack.history.slice(0, at > 0 ? at : 1);
  $('#okno h2').textContent = t.popTitle(pack.version);
  $('#okno .telo').replaceChildren(...news.map(notes), el('p', { textContent: t.popCount(doable().length), style: 'margin-top:12px' }));
  $('#okno').returnValue = ''; $('#okno').showModal();
}
$('#okno').addEventListener('close', () => { if ($('#okno').returnValue === 'ano') update(); });

async function update() {
  mode = 'working'; prog = null; error = null; tab = 'zmeny'; draw();
  try { await invoke('update', { folder: set.folder }); finished = true; set.seen = pack.version; await save(); await check(); }
  catch (e) { await check(); showError(e); }
}

listen('progress', e => { if (mode !== 'working') return; prog = e.payload; light(); });
// Během stahování se mění jen stav a lišta, seznam se nepřekresluje.
const light = () => { const t = T(); $('#stav').textContent = prog.files === prog.count ? t.swapping : t.working(prog.files, prog.count, mb(prog.done), mb(prog.total)); $('#lista').style.transform = `scaleX(${prog.total ? prog.done / prog.total : 1})`; $('#akce').disabled = prog.files === prog.count; };

$('#akce').onclick = () => mode === 'working' ? invoke('stop') : mode === 'offline' ? start() : doable().length && !error ? update() : check();
$('#zmenit').onclick = choose;
$('#slozka').onclick = () => invoke('open', { target: set.folder });
$('#jina').onclick = async () => { try { const f = await invoke('pick'); if (f) await use(f); } catch (e) { showError(e); } };
$('#hledat').oninput = panel;
document.querySelectorAll('[data-tab]').forEach(b => b.onclick = () => { tab = b.dataset.tab; draw(); $('#panel').scrollTop = 0; });
document.querySelectorAll('[data-lang]').forEach(b => b.onclick = () => { lang = set.lang = b.dataset.lang; save(); draw(); });
document.addEventListener('contextmenu', e => e.preventDefault());

// Scéna: lucerna ukazuje stav, drak sleduje kurzor a po dokončení usne.
const cv = $('#scena'), cx = cv.getContext('2d'); cv.width = W; cv.height = H;
const img = cx.createImageData(W, H), calm = matchMedia('(prefers-reduced-motion: reduce)');
const now = { light: 0, eyes: 0, look: [0, 0] }, mouse = [0, 0]; let last = 0, blink = 4;
addEventListener('mousemove', e => { mouse[0] = Math.max(-1, Math.min(1, (e.clientX - 110) / 420)); mouse[1] = Math.max(-1, Math.min(1, (e.clientY - innerHeight * .87) / 300)); });
function frame(ms) {
  requestAnimationFrame(frame);
  if (ms - last < 45) return;
  const t = ms / 1000; last = ms;
  const p = prog?.total ? prog.done / prog.total : 0;
  const want = { setup: .6, setupBusy: .85, setupDone: 1.05, loading: .3, checking: .4, choose: .62, offline: .02, working: .25 + p * .85, ready: steps.length ? .55 : 1 }[mode];
  if (t > blink) blink = t + 3 + Math.random() * 4;
  const open = mode === 'ready' && finished && !steps.length ? 0 : blink - t < .16 ? 0 : mode === 'loading' ? .5 : 1, ease = calm.matches ? 1 : .09;
  now.light += (want - now.light) * ease; now.eyes += (open - now.eyes) * (calm.matches ? 1 : .5);
  mouse.forEach((m, i) => now.look[i] += (m - now.look[i]) * .25);
  render(img.data, { t: calm.matches ? 0 : t, ...now });
  cx.putImageData(img, 0, 0);
}
requestAnimationFrame(frame);

set = await invoke('load');
lang = set.lang ?? 'cs';
setup = await invoke('setup_info');
if (setup) { mode = 'setup'; draw(); } else start();
