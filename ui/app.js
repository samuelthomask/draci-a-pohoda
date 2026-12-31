import texts from './texty.js';
import { render, lamp, W, H } from './scena.js';
import { makeCatalog } from './katalog.js';

const { invoke } = window.__TAURI__.core, { listen } = window.__TAURI__.event;
const $ = s => document.querySelector(s), $$ = s => [...document.querySelectorAll(s)];
const calm = matchMedia('(prefers-reduced-motion: reduce)');
let set = {}, lang = 'cs', pack = null, steps = [], sets = [], setBusy = null, tab = 'zmeny', mode = 'loading', prog = null, finished = false, found = [], error = null, setup = null, group = 'mods', appNew = false, kind = null, launchers = [], here = new Set(), playing = false, renewing = false, account = null, login = null;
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
const newer = (a, b) => { const [x, y] = [a, b].map(v => v.split('.').map(Number)); for (let i = 0; i < 3; i++) if (x[i] !== y[i]) return x[i] > y[i]; return false; };

/* ---------- pohyb ---------- */
const OUT = 'cubic-bezier(.16, 1, .3, 1)';
/** Řádky naskládá za sebou. x je směr, odkud přijíždějí. */
function arrive(nodes, x = 0) {
  if (calm.matches) return;
  nodes.slice(0, 16).forEach((n, i) => n.animate([{ opacity: 0, transform: `translate(${x * 36}px, ${x ? 0 : 18}px)` }, { opacity: 1, transform: 'none' }], { duration: 520, delay: i * 28, easing: OUT, fill: 'backwards' }));
}
/** Podtržení nebo výplň, která přejede k vybranému tlačítku. */
function slide(box) {
  const on = box.querySelector('[aria-selected=true], [aria-pressed=true]');
  if (!on?.offsetWidth) return;
  const bar = box.querySelector('.posuv') ?? box.appendChild(el('span', { className: 'posuv', ariaHidden: 'true' }));
  const first = !bar.style.width;
  if (first) bar.style.transition = 'none';
  Object.assign(bar.style, { width: on.offsetWidth + 'px', height: on.offsetHeight + 'px', transform: `translate(${on.offsetLeft}px, ${on.offsetTop}px)` });
  if (first) { bar.offsetWidth; bar.style.transition = ''; }
}
const slideAll = () => ['nav', '#druhy', '#kat-druh', '.jazyk'].forEach(s => slide($(s)));
/** Celé stránky se prolnou, drak vedle běží dál. */
const view = m => m.startsWith('setup') ? m === 'setupDone' ? 'hotovo' : 'instalace' : m === 'choose' ? 'vyber' : m === 'waiting' ? 'cekej' : ['loading', 'checking', 'offline'].includes(m) ? 'cekani' : 'obsah';
async function go(next) {
  const change = view(next) !== view(mode); mode = next;
  if (!change || calm.matches || document.hidden || !document.startViewTransition) return draw();
  const t = document.startViewTransition(draw); t.ready.catch(() => {}); t.finished.catch(() => {});
  await t.updateCallbackDone;
}
function say(node, text) {
  if (node.textContent === text) return;
  node.textContent = text;
  if (!calm.matches && mode !== 'working') node.animate([{ opacity: 0, transform: 'translateY(6px)' }, { opacity: 1, transform: 'none' }], { duration: 380, easing: OUT });
}
const tick = () => { const s = el('span', { className: 'fajfka' }); s.innerHTML = '<svg viewBox="0 0 20 20" aria-hidden="true"><path d="M4 10.5 8.4 15 16 5.5" pathLength="1"/></svg>'; return s; };

function showError(e) { error = e; if (e && ['working', 'checking'].includes(mode)) mode = 'ready'; draw(); }

/* ---------- obsah ---------- */
function row(name, sub, icon, cls, side, path = '') {
  const letter = () => el('i', { textContent: name[0].toUpperCase() }), pic = icon ? el('img', { src: icon, alt: '', loading: 'lazy' }) : letter();
  pic.onerror = () => pic.replaceWith(letter());
  const r = el('div', { className: 'radek ' + cls }, pic, el('div', {}, el('strong', { textContent: name }), el('small', { textContent: sub, title: sub })), side);
  r.dataset.path = path; return r;
}
const link = (text, url) => el('button', { className: 'odkaz', textContent: text, onclick: () => invoke('open', { target: url }) });
const notes = r => el('ul', {}, ...(r[lang]?.length ? r[lang] : r.cs).map(t => el('li', { textContent: t })));
const release = r => el('article', { className: 'verze' }, el('h3', { textContent: r.version }, el('time', { textContent: new Date(r.date).toLocaleDateString(lang) })), notes(r));

// Malé ukázky toho, co sada udělá.
const ART = {
  gui: '<div class="plovak"><b></b><b></b><b></b><b></b><b></b><b></b><b></b><b></b><b></b><b></b><b></b><b></b></div>',
  klavesy: '<kbd>W</kbd><kbd>A</kbd><kbd>S</kbd><kbd>D</kbd>',
  obraz: '<u></u><u></u><u></u><u></u>',
  packy: '<s></s><s></s><s></s>',
  letani: '<svg viewBox="0 0 60 30"><path d="M30 13 4 4l7 10L2 17l17 3 11 7 11-7 17-3-9-3 7-10z"/></svg>',
};
function setRow(p) {
  const t = T(), s = sets.find(x => x.id === p.id) ?? {}, busy = setBusy === p.id;
  const art = el('div', { className: 'ukazka u-' + p.id }); art.innerHTML = ART[p.id] ?? '';
  const act = async (cmd) => { setBusy = p.id; error = null; draw(); try { await invoke(cmd, { folder: set.folder, id: p.id }); burst(14); } catch (e) { error = e; } sets = await invoke('presets', { folder: set.folder }).catch(() => []); setBusy = null; draw(); $(`[data-sada=${p.id}] button`)?.focus({ preventScroll: true }); };
  const r = el('div', { className: 'sada' }, art, el('div', {}, el('h3', { textContent: p.name[lang] ?? p.name.cs }), el('p', { textContent: p.text[lang] ?? p.text.cs })),
    el('div', { className: 'volby' }, s.applied && !busy ? el('span', { className: 'pouzito' }, tick(), t.used) : el('button', { className: 'druhe', textContent: busy ? t.using : t.use, disabled: !!setBusy, onclick: () => act('preset_apply') }),
      s.backup && !busy ? el('button', { className: 'odkaz', textContent: t.undo, disabled: !!setBusy, onclick: () => act('preset_restore') }) : null));
  r.dataset.sada = p.id; return r;
}

/** Přihlášení správce. Komu nepatří, toho nezajímá, proto je až dole. */
function accountRow() {
  const t = T();
  if (!account?.ready) return null;
  const side = account.user ? [el('span', { className: 'pouzito' }, tick(), account.user), el('button', { className: 'odkaz', textContent: t.signOut, onclick: async () => { await invoke('github_logout').catch(showError); account.user = null; draw(); } })]
    : login ? [el('b', { className: 'kod', textContent: login.code }), el('button', { className: 'druhe', textContent: t.openGitHub, onclick: () => { navigator.clipboard?.writeText(login.code).catch(() => {}); invoke('open', { target: 'https://github.com/login/device' }); } }), el('button', { className: 'odkaz', textContent: t.later, onclick: () => { login = null; draw(); } })]
    : [el('button', { className: 'druhe', textContent: t.signIn, onclick: signIn })];
  return el('div', { className: 'spravce' }, el('div', {}, el('h3', { textContent: t.admin }), el('p', { textContent: login ? t.signCode : account.user ? t.adminOn : t.adminText })), el('div', { className: 'volby' }, ...side));
}
async function signIn() {
  error = null;
  try {
    const mine = login = await invoke('github_start'); draw();
    while (login === mine) {
      await new Promise(r => setTimeout(r, (mine.interval + 1) * 1000));
      const user = login === mine && await invoke('github_poll');
      if (user) { account.user = user; burst(40); break; }
    }
  } catch (e) { error = e; }
  login = null; draw();
}

let lastKey = '', lastTab = 0;
const tops = new Map(); // kam až byl Katalog odrolovaný, ať se tam jde vrátit
function panel() {
  const t = T(), icons = Object.fromEntries(pack.items.map(i => [i.id, i.icon])), box = $('#panel');
  const order = ['zmeny', 'mody', 'nastaveni', 'novinky', 'katalog'].indexOf(tab) * 10 + (tab === 'mody' ? GROUPS.indexOf(group) : 0), key = tab === 'katalog' ? catalog.key : [tab, group, steps.length, finished, mode === 'working'].join();
  const show = nodes => {
    const top = box.scrollTop; box.replaceChildren(...nodes);
    if (key !== lastKey) { tops.set(lastKey, top); box.scrollTop = tab === 'katalog' && tops.get(key) || 0; arrive(nodes, Math.sign(order - lastTab)); } else box.scrollTop = top;
    lastKey = key; lastTab = order;
  };
  if (tab === 'katalog') return show(catalog.nodes());
  if (tab === 'novinky') return show(pack.history.map(release));
  if (tab === 'nastaveni') return show([el('p', { className: 'uvod', textContent: t.setsText }), ...(pack.presets ?? []).map(setRow), accountRow()].filter(Boolean));
  if (tab === 'mody') {
    const q = $('#hledat').value.toLowerCase(), list = pack.items.filter(i => kindOf(i.path) === group && (i.name + i.path).toLowerCase().includes(q));
    return show(list.length ? list.map(i => row(i.name, file(i.path), i.icon, '', el('span', { className: 'rada' }, admin() ? catalog.state(i.id) === 'pryc' ? el('button', { className: 'odkaz', textContent: t.cat.keep, onclick: () => catalog.drop(i.id) }) : el('button', { className: 'odkaz', textContent: t.cat.remove, onclick: () => catalog.remove(i) }) : null, i.page ? link(t.page, i.page) : null))) : [el('p', { className: 'prazdno', textContent: t.nothing })]);
  }
  if (!steps.length && mode === 'working') return show([el('div', { className: 'prazdno' }, el('h2', { textContent: t.prepTitle }), el('p', { textContent: t.prepText }))]);
  if (!steps.length) return show([el('div', { className: 'prazdno' }, el('h2', { textContent: finished ? t.doneTitle : t.emptyTitle }), el('p', { textContent: t.emptyText }), finished && kind === 'modrinth' ? el('p', { textContent: t.memory }) : null)]);
  const word = { add: t.add, update: t.upd, remove: t.remove, config: t.config }, manual = steps.filter(s => s.kind === 'manual');
  const side = s => here.has(s.id) ? tick() : s.kind === 'manual' ? link(t.openPage, s.page) : el('em', { textContent: word[s.kind] });
  const line = s => row(s.name, file(s.kind === 'remove' ? s.from[0] : s.path) + (s.kind === 'update' && file(s.from[0]) !== file(s.path) ? `, ${t.was} ${file(s.from[0])}` : ''), icons[s.id], s.kind,
    side(s), s.path);
  show([...(manual.length ? [el('div', { className: 'prazdno', style: 'padding:14px 0' }, el('h2', { textContent: t.onlyManualTitle(manual.length) }), el('p', { textContent: t.manualText }))] : []), ...manual.map(line), ...grouped(doable(), line)]);
}

const admin = () => !!account?.user;
function catalogBar() {
  const box = $('#kat-druh'), t = T(), sort = $('#kat-razeni');
  if (!box.querySelector('button')) box.append(...['mod', 'resourcepack', 'shader'].map(k => { const b = el('button', { onclick: () => { catalog.kind = k; } }); b.dataset.k = k; return b; }));
  box.querySelectorAll('button').forEach(b => { b.textContent = t.groups[{ mod: 'mods', resourcepack: 'resourcepacks', shader: 'shaderpacks' }[b.dataset.k]]; b.setAttribute('aria-pressed', b.dataset.k === catalog.kind); });
  sort.ariaLabel = t.cat.sort; sort.replaceChildren(...Object.entries(t.cat.sorts).map(([value, textContent]) => el('option', { value, textContent, selected: value === catalog.sort })));
}

function groupBar() {
  const box = $('#druhy');
  if (!box.querySelector('button')) box.append(...GROUPS.filter(g => g !== 'config').map(g => { const b = el('button', { onclick: () => { group = g; draw(); } }); b.dataset.g = g; return b; }));
  box.querySelectorAll('button').forEach(b => { b.textContent = `${T().groups[b.dataset.g]} ${pack.items.filter(i => kindOf(i.path) === b.dataset.g).length}`; b.setAttribute('aria-pressed', b.dataset.g === group); });
}

function drawSetup() {
  const t = T(), done = mode === 'setupDone', busy = mode === 'setupBusy';
  $('#i-nadpis').textContent = done ? t.setupDone : t.setupTitle; $('#i-text').textContent = done ? t.setupDoneText : t.setupText;
  $('#i-volby').hidden = done; $('#i-slozka').textContent = $('#i-slozka').title = setup.dir;
  $('#i-zmenit').disabled = $('#i-plocha').disabled = $('#i-akce').disabled = busy;
  $('#i-akce').textContent = done ? t.setupLaunch : busy ? t.setupBusy : t.setupGo;
}

function draw() {
  const t = T(), n = doable().length, v = view(mode), work = mode === 'working';
  document.documentElement.lang = lang;
  $$('[data-t]').forEach(e => e.textContent = t[e.dataset.t]);
  $$('[data-lang]').forEach(b => b.setAttribute('aria-pressed', b.dataset.lang === lang));
  $('#hledat').placeholder = $('#hledat').ariaLabel = t.search;
  $('#instalace').hidden = !setup; if (setup) drawSetup();
  $('#vyber').hidden = v !== 'vyber'; $('#cekej').hidden = v !== 'cekej'; $('#obsah').hidden = v !== 'obsah'; $('footer').hidden = !!setup || ['vyber', 'cekej'].includes(v);
  $('#nova').hidden = !appNew || v !== 'obsah' || work; $('#nova button').textContent = renewing ? t.renewing : pack?.app.file ? t.update : t.download; $('#nova button').disabled = renewing;
  if (!work || !prog) say($('#stav'), { loading: t.loading, checking: t.checking, choose: t.choose, waiting: 'Modrinth App', offline: t.offlineShort, working: steps.length ? t.loading : t.prepTitle, ready: n ? t.ready(pack?.version) : steps.length ? '' : t.current(pack?.version) }[mode] ?? t.setupStatus);
  const hid = $('#chyba').hidden; $('#chyba').hidden = !error;
  if (error) { $('#chyba').textContent = `${t.err[error.code] ?? error} ${['hash', 'restore', 'disk', 'duplicate', 'needs', 'nover'].includes(error.code) ? error.detail : ''}`; if (hid && !calm.matches) $('#chyba').animate([{ opacity: 0, transform: 'translateX(-14px)' }, { transform: 'translateX(5px)', offset: .55 }, { opacity: 1, transform: 'none' }], { duration: 420, easing: 'ease-out' }); }
  const act = $('#akce');
  act.textContent = work ? t.stop : n && mode === 'ready' ? t.update : steps.length || mode === 'offline' ? t.again : mode === 'ready' ? playing ? t.playing : kind ? t.play : t.upToDate : t.checking;
  act.disabled = ['loading', 'checking'].includes(mode) || (work && !!prog && prog.files === prog.count) || (mode === 'ready' && !steps.length && (!kind || playing)) || !!setBusy;
  const cat = tab === 'katalog' && v === 'obsah' && !work && catalog.view !== 'zmeny';
  if (cat) { act.textContent = t.cat.changes(catalog.count()); act.disabled = !catalog.count(); }
  act.hidden = tab === 'katalog' && !work && catalog.view === 'zmeny';
  $('#zmenit').hidden = work; $('#slozka').textContent = $('#slozka').title = set.folder ?? '';
  $('#prubeh').classList.toggle('jede', work);
  $('#pocet').textContent = steps.length || '';
  $$('[data-tab]').forEach(b => b.setAttribute('aria-selected', b.dataset.tab === tab)); $('#druhy').hidden = tab !== 'mody'; $('#kat').hidden = !(tab === 'katalog' && catalog.view === 'hledani'); $('#hledat').hidden = $('#druhy').hidden && $('#kat').hidden;
  $('[data-tab=katalog]').hidden = !admin(); if (tab === 'katalog') catalogBar();
  if (v === 'vyber') $('#nalezene').replaceChildren(...(found.length ? found.map(f => el('li', {}, el('button', { onclick: () => use(f.path) }, el('strong', { textContent: f.name }), el('small', { textContent: `${f.launcher}, ${t.modsHere(f.mods)}` }), el('small', { textContent: f.path })))) : [el('li', { textContent: t.noneFound })]));
  if (v === 'vyber') {
    $('#novy').classList.toggle('prvni', !found.length); $('#novy-text').textContent = launchers.length ? t.newText : t.noLauncher;
    $('#launchery').replaceChildren(...(launchers.length ? launchers.map(k => el('li', {}, el('button', { onclick: () => install(k) }, el('strong', { textContent: t.launcher[k][0] }), el('small', { textContent: t.launcher[k][1] })))) : [el('li', {}, link('Modrinth App', 'https://modrinth.com/app'))]));
  }
  if (v === 'obsah') { groupBar(); panel(); }
  slideAll();
}

/* ---------- děj ---------- */
async function choose() {
  error = null; [found, launchers] = await Promise.all(['find', 'launchers'].map(c => invoke(c).catch(() => [])));
  await go('choose'); arrive([...$('#nalezene').children, ...$('#launchery').children]);
}
async function use(folder) { set.folder = folder; await save(); await check(); }

/** Instalace od nuly: instance v launcheru, pak se stáhne všechno jako při aktualizaci. */
async function install(k) {
  prog = null; shown.done = shown.bar = 0; error = null; tab = 'zmeny'; steps = []; await go('working');
  try {
    let folder = await invoke('create', { kind: k });
    if (!folder) {
      await go('waiting');
      while (mode === 'waiting' && !(folder = await invoke('modrinth_new'))) await new Promise(r => setTimeout(r, 1000));
      if (mode !== 'waiting') return;
    }
    await use(folder);
  } catch (e) { await choose(); return showError(e); }
  if (mode === 'ready' && doable().length) await update();
}
/** Ručně stahované soubory hlídá samo, a když dorazí všechny, dokončí instalaci. */
setInterval(async () => {
  const manual = steps.filter(s => s.kind === 'manual');
  if (mode !== 'ready' || !manual.length) return;
  const ids = await invoke('arrived', { folder: set.folder }).catch(() => []);
  if (mode !== 'ready' || ids.length === here.size) return;
  here = new Set(ids); burst(10);
  if (doable().length || !manual.every(s => here.has(s.id))) return draw();
  await sync();
}, 2000);
/** Srovná hru s packem. Vrací, jestli se to povedlo celé. */
async function sync() {
  await check(); if (mode === 'ready' && doable().length) await update();
  return mode === 'ready' && !error && !doable().length;
}
async function play() {
  error = null; playing = true; draw();
  try { await invoke('play', { folder: set.folder }); burst(30); if (kind === 'vanilla') say($('#stav'), T().playVanilla); await new Promise(r => setTimeout(r, 6000)); } catch (e) { error = e; }
  playing = false; draw();
}

async function check() {
  here = new Set();
  error = null; if (mode !== 'working') await go('checking');
  try { steps = await invoke('check', { folder: set.folder }); sets = await invoke('presets', { folder: set.folder }).catch(() => []); kind = await invoke('launcher', { folder: set.folder }).catch(() => null); await go('ready'); }
  catch (e) { steps = []; if (['nofolder', 'otherpack'].includes(e.code)) await choose(); showError(e); }
}

async function start() {
  error = null; await go('loading');
  try { pack = await invoke('fetch'); } catch (e) { await go('offline'); return showError(e); }
  await catalog.resume().catch(showError); error = null;
  invoke('github_user').then(a => { account = a; draw(); }).catch(() => {});
  appNew = newer(pack.app.version, await invoke('version'));
  if (appNew && pack.app.file && await askApp()) { await renew(); if (!error) return; }
  const failed = error;
  if (!set.folder) await choose(); else await check();
  if (failed) return showError(failed);
  if (mode === 'ready' && doable().length && !finished) ask();
}

/** Zeptá se v okně a počká na odpověď. */
function confirm(title, nodes, yes, no = T().later) {
  $('#okno h2').textContent = title; $('#okno .telo').replaceChildren(...nodes.filter(Boolean));
  $('#okno .hlavni').textContent = yes; $('#okno .druhe').textContent = no;
  $('#okno').returnValue = ''; $('#okno').showModal(); arrive($$('#okno li, #okno .telo > p, #okno form'));
  return new Promise(r => $('#okno').addEventListener('close', () => r($('#okno').returnValue === 'ano'), { once: true }));
}
/** Nabídne novou verzi samotného updateru. */
const askApp = () => confirm(T().appTitle(pack.app.version), [el('p', { textContent: T().appText(mb(pack.app.file.size)) })], T().updateNow);
/** Když to vyjde, program se sám zavře a otevře v nové verzi. */
async function renew() {
  if (!pack.app.file) return invoke('open', { target: pack.app.url });
  error = null; renewing = true; draw(); say($('#stav'), T().renewing);
  try { await invoke('self_update'); } catch (e) { renewing = false; showError(e); }
}

/** Okno „je tu nová verze“ ukáže novinky od verze, kterou hráč naposledy instaloval. */
async function ask() {
  const t = T(), at = pack.history.findIndex(h => h.version === set.seen), news = pack.history.slice(0, at > 0 ? at : 1);
  if (await confirm(t.popTitle(pack.version), [...news.map(notes), el('p', { textContent: t.popCount(doable().length), style: 'margin-top:12px' })], t.updateNow)) update();
}

async function update() {
  prog = null; shown.done = shown.bar = 0; error = null; tab = 'zmeny'; await go('working');
  try { await invoke('base', { folder: set.folder }); await invoke('update', { folder: set.folder }); finished = true; set.seen = pack.version; await save(); await until(() => shown.bar > .995); burst(46); await check(); }
  catch (e) { await check(); showError(e); }
}
const until = async (ok, ms = 1200) => { for (const t = Date.now(); !ok() && Date.now() - t < ms;) await new Promise(r => setTimeout(r, 40)); };

listen('progress', e => {
  if (mode !== 'working') return;
  prog = e.payload;
  const r = prog.ready && $$('.radek').find(r => r.dataset.path === prog.ready);
  if (r) { r.classList.add('hotovo'); r.querySelector('em')?.replaceWith(tick()); burst(2); }
  $('#akce').disabled = prog.files === prog.count;
});

$('#akce').onclick = () => tab === 'katalog' && mode !== 'working' ? catalog.show('zmeny') : mode === 'working' ? invoke('stop') : mode === 'offline' ? start() : doable().length ? update() : !steps.length && kind ? play() : check();
$('#zmenit').onclick = choose;
$('#slozka').onclick = () => invoke('open', { target: set.folder });
$('#nova button').onclick = renew;
$('#cekej-zpet').onclick = choose;
$('#jina').onclick = async () => { try { const f = await invoke('pick'); if (f) await use(f); } catch (e) { showError(e); } };
$('#hledat').oninput = e => tab === 'katalog' ? catalog.type(e.target.value) : panel();
$('#kat-razeni').onchange = e => { catalog.sort = e.target.value; };
$('#i-zmenit').onclick = async () => { const d = await invoke('setup_pick'); if (d) setup.dir = d; draw(); };
$('#i-akce').onclick = async () => {
  if (mode === 'setupDone') return invoke('setup_launch', { dir: setup.dir });
  error = null; await go('setupBusy');
  try { await invoke('setup_run', { dir: setup.dir, desktop: $('#i-plocha').checked }); burst(46); await go('setupDone'); } catch (e) { error = e; await go('setup'); }
  $('#i-akce').focus();
};
$$('[data-tab]').forEach(b => b.onclick = () => { tab = b.dataset.tab; error = null; $('#hledat').value = tab === 'katalog' ? catalog.text : ''; draw(); if (tab === 'katalog') catalog.open(); });
$$('[data-lang]').forEach(b => b.onclick = () => { lang = set.lang = b.dataset.lang; save(); draw(); });
document.addEventListener('contextmenu', e => e.preventDefault());
addEventListener('resize', slideAll); document.fonts.ready.then(slideAll);

const catalog = makeCatalog({
  el, invoke, T, draw, confirm, sync, burst: n => burst(n), recheck: check, get lang() { return lang; }, get folder() { return set.folder; },
  get pack() { return pack; }, set pack(p) { pack = p; }, error(e) { error = e; if (e) draw(); }, failed: () => error,
});

/* ---------- krčma ---------- */
const cv = $('#scena'), cx = cv.getContext('2d'); cv.width = W; cv.height = H;
const img = cx.createImageData(W, H), now = { light: 0, eyes: 0, look: [0, 0], sleep: 0 }, mouse = [0, 0], shown = { done: 0, bar: 0 };
const lantern = { angle: .16, speed: 0 }; let sparks = [], blink = 3, last = 0, wake = 0;
/** Jiskry z lucerny. */
function burst(n) { if (calm.matches) return; const [x, y] = lamp(lantern.angle); for (; n > 0; n--) sparks.push({ x, y, vx: (Math.random() - .5) * 46, vy: -12 - Math.random() * 38, life: 1, fade: .5 + Math.random() * .6 }); }
const dust = Array.from({ length: 16 }, (_, i) => ({ x: Math.random() * W, y: 20 + Math.random() * 150, p: i }));

addEventListener('pointermove', e => {
  mouse[0] = Math.max(-1, Math.min(1, (e.clientX - 110) / 420)); mouse[1] = Math.max(-1, Math.min(1, (e.clientY - innerHeight * .87) / 300));
  document.body.style.setProperty('--mx', (e.clientX / innerWidth - .5).toFixed(3)); document.body.style.setProperty('--my', (e.clientY / innerHeight - .5).toFixed(3));
});
/** Do lucerny jde šťouchnout, spícího draka klik na chvíli vzbudí. */
cv.addEventListener('pointerdown', e => {
  const b = cv.getBoundingClientRect(), k = Math.max(b.width / W, b.height / H), x = (e.clientX - b.left - (b.width - W * k) / 2) / k, y = H - (b.bottom - e.clientY) / k, [lx, ly] = lamp(lantern.angle);
  if (Math.hypot(x - lx, y - ly) < 16) { lantern.speed += (lx - x || 1) > 0 ? 1.5 : -1.5; burst(10); } else if (y > 170) { wake = last / 1000 + 3; blink = last / 1000 + .16; }
});

function frame(ms) {
  requestAnimationFrame(frame);
  const dt = Math.min(.05, (ms - last) / 1000); if (dt < .012) return;
  const t = ms / 1000, near = (rate) => calm.matches ? 1 : 1 - Math.exp(-dt * rate); last = ms;
  if (mode === 'working' && prog) {
    shown.done += (prog.done - shown.done) * near(9); shown.bar += ((prog.total ? prog.done / prog.total : 1) - shown.bar) * near(9);
    $('#stav').textContent = prog.name === 'Forge' && shown.bar > .99 ? T().forge : prog.files === prog.count && shown.bar > .99 ? T().swapping : T().working(prog.files, prog.count, mb(shown.done), mb(prog.total));
  }
  $('#lista').style.transform = `scaleX(${shown.bar})`;
  const want = { setup: .62, setupBusy: .85, setupDone: 1.05, loading: .3, checking: .4, choose: .62, waiting: .75, offline: .02, working: .3 + shown.bar * .8, ready: steps.length ? .6 : 1 }[mode];
  const asleep = mode === 'ready' && finished && !steps.length && t > wake;
  if (t > blink) blink = t + 2.5 + Math.random() * 4;
  now.light += (want - now.light) * near(2.6);
  now.eyes += ((asleep ? 0 : blink - t < .15 ? 0 : mode === 'loading' ? .5 : 1) - now.eyes) * near(asleep ? 2.2 : 22);
  now.sleep += ((asleep ? 1 : 0) - now.sleep) * near(1.2);
  mouse.forEach((m, i) => now.look[i] += (m - now.look[i]) * near(7));
  // Kyvadlo s lehkým průvanem, po šťouchnutí se samo uklidní.
  lantern.speed += (-lantern.angle * 5.2 - lantern.speed * .32 + Math.sin(t * .9) * .22 + Math.sin(t * 2.3) * .1) * dt; lantern.angle += lantern.speed * dt;
  if (mode === 'working' && Math.random() < dt * 14) burst(1);
  sparks = sparks.filter(s => (s.life -= dt * s.fade) > 0); for (const s of sparks) { s.vy += 16 * dt; s.vx += Math.sin(t * 5 + s.y) * 14 * dt; s.x += s.vx * dt; s.y += s.vy * dt; }
  const [lx, ly] = lamp(lantern.angle);
  for (const d of dust) { d.x = (d.x + Math.sin(t * .4 + d.p) * 3 * dt + W) % W; d.y -= 2.2 * dt; if (d.y < 16) d.y = 172; }
  const motes = dust.map(d => [d.x, d.y, Math.max(0, .34 - Math.hypot(d.x - lx, d.y - ly) / 260) * now.light * (.6 + Math.sin(t * 1.3 + d.p) * .4)]);
  render(img.data, { ...now, t: calm.matches ? 0 : t, swing: calm.matches ? 0 : lantern.angle, breath: calm.matches ? 0 : .5 + Math.sin(t * (asleep ? 1.1 : 1.9)) * .5, sparks: calm.matches ? [] : [...motes, ...sparks.map(s => [s.x, s.y, s.life])] });
  cx.putImageData(img, 0, 0);
}
requestAnimationFrame(frame);

set = await invoke('load');
lang = set.lang ?? 'cs';
setup = await invoke('setup_info');
if (setup) await go('setup'); else start();
