// Katalog z Modrinthu a příprava nové verze packu. Vidí ho jen správce přihlášený přes GitHub.
import { marked } from './marked.js';

const API = 'https://api.modrinth.com/v2/', KEY = 'navrh', PAGE = 20;
const KINDS = { mod: 'mods', resourcepack: 'resourcepacks', shader: 'shaderpacks' };
const LOADERS = { mod: ['forge'], resourcepack: ['minecraft'], shader: ['iris', 'optifine'] };
const api = async path => { const r = await fetch(API + path).catch(() => null); if (!r) throw { code: 'offline', detail: '' }; if (!r.ok) throw { code: 'modrinth', detail: r.status }; return r.json(); };
const q = v => encodeURIComponent(JSON.stringify(v));
const plain = s => s.toLowerCase().replace(/[^a-z0-9]/g, '');

/* Popis píše autor modu, může v něm být cokoli. Převezmou se jen známé značky, žádné atributy ani skripty. */
const KEEP = new Set('P BR HR UL OL LI STRONG B EM I S DEL CODE PRE BLOCKQUOTE TABLE THEAD TBODY TR TH TD DETAILS SUMMARY'.split(' '));
const DROP = new Set('SCRIPT STYLE IFRAME OBJECT EMBED SVG MATH TEMPLATE NOSCRIPT TITLE FORM INPUT BUTTON TEXTAREA SELECT'.split(' '));
export function safe(html, el, open) {
  const copy = n => {
    if (n.nodeType === 3) return [n.textContent];
    if (n.nodeType !== 1 || DROP.has(n.tagName.toUpperCase())) return [];
    const kids = [...n.childNodes].flatMap(copy), tag = n.tagName;
    if (tag === 'IMG') return /^https:\/\//.test(n.getAttribute('src') ?? '') ? [el('img', { src: n.getAttribute('src'), alt: n.alt, loading: 'lazy', ...(parseInt(n.getAttribute('width')) > 0 && !n.getAttribute('width').includes('%') ? { width: parseInt(n.getAttribute('width')) } : {}) })] : [];
    if (tag === 'A') { const u = n.getAttribute('href') ?? ''; return u.startsWith('https://modrinth.com/') ? [el('a', { href: '#', onclick: e => { e.preventDefault(); open(u); } }, ...kids)] : kids; }
    if (/^H[1-6]$/.test(tag)) return [el(tag < 'H3' ? 'h3' : 'h4', {}, ...kids)];
    return KEEP.has(tag) ? [el(tag.toLowerCase(), {}, ...kids)] : kids;
  };
  return [...new DOMParser().parseFromString(html, 'text/html').body.childNodes].flatMap(copy);
}

export function makeCatalog(app) {
  const { el, invoke } = app, $ = s => document.querySelector(s);
  const empty = () => ({ add: [], remove: [], tried: [], on: false, notes: null, released: null });
  let d = { ...empty(), ...JSON.parse(localStorage.getItem(KEY) ?? '{}') };
  let kind = 'mod', sort = 'relevance', text = '', hits = null, total = 0, page = null, view = 'hledani', busy = false, ask = 0, list = 0;
  const T = () => app.T().cat, save = () => localStorage.setItem(KEY, JSON.stringify(d));
  const num = n => new Intl.NumberFormat(app.lang, { notation: 'compact', maximumFractionDigits: 1 }).format(n);
  const count = () => d.add.filter(a => !a.dep).length + d.remove.length;
  const nextVersion = () => app.pack.version.replace(/\d+$/, n => +n + 1);
  const same = id => i => i.id.split('#')[0] === id;
  const state = id => d.remove.some(same(id)) ? 'pryc' : d.add.some(a => a.id === id) ? 'pridano' : app.pack.items.some(same(id)) ? 'vpacku' : '';
  /** Co přesně dostane Rust. */
  const payload = () => ({ add: d.add.map(({ id, name, path, size, sha512, url, page, icon }) => ({ id, name, path, size, sha512, url, page, icon })), remove: d.remove.map(r => r.id), undo: d.tried.filter(p => !d.add.some(a => a.path === p)) });
  const changed = () => { d.notes = null; save(); app.draw(); };
  const guard = async work => { if (busy) return; busy = true; app.error(null); try { await work(); } catch (e) { app.error(e); } busy = false; app.draw(); };

  /* ---------- Modrinth ---------- */
  async function search(more) {
    const mine = ++ask, facets = [['project_type:' + kind], ['versions:' + app.pack.minecraft], ...(kind === 'mod' ? [['categories:forge']] : [])];
    if (!more) { hits = null; list++; app.draw(); }
    try {
      const r = await api(`search?query=${encodeURIComponent(text)}&index=${sort}&limit=${PAGE}&offset=${more ? hits.length : 0}&facets=${q(facets)}`);
      if (mine !== ask) return;
      hits = more ? [...hits, ...r.hits] : r.hits; total = r.total_hits;
    } catch (e) { if (mine !== ask) return; hits ??= []; app.error(e); }
    app.draw();
  }
  const typeOf = p => p.project_type === 'mod' ? 'mod' : KINDS[p.project_type] ? p.project_type : 'mod';
  const versionsOf = (id, type) => api(`project/${id}/version?loaders=${q(LOADERS[type])}&game_versions=${q([app.pack.minecraft])}`);
  const best = list => list.find(v => v.version_type === 'release') ?? list[0];

  async function detail(id) {
    const mine = ++ask, back = view === 'stranka' ? page : null; view = 'stranka'; page = null; app.error(null); app.draw();
    try {
      const p = await api('project/' + encodeURIComponent(id)), type = typeOf(p), versions = await versionsOf(p.id, type);
      const v = best(versions), names = await needs(v);
      if (mine === ask) page = { p, type, versions, v, needs: names, back, open: mine };
    } catch (e) { if (mine !== ask) return; view = 'hledani'; hits ?? search(); app.error(e); }
    app.draw();
  }
  /** Knihovny, které v packu ještě nejsou. Vrací projekty i s verzí, bez verze ji Modrinth pro naši hru nemá. */
  async function needs(v, seen = new Set()) {
    const ids = (v?.dependencies ?? []).filter(x => x.dependency_type === 'required' && x.project_id && !seen.has(x.project_id) && !['vpacku', 'pridano'].includes(state(x.project_id))).map(x => x.project_id);
    if (!ids.length) return [];
    ids.forEach(i => seen.add(i));
    const out = [];
    for (const p of await api('projects?ids=' + q(ids))) {
      if (app.pack.items.some(i => plain(i.name) === plain(p.title))) continue; // máme ho z CurseForge
      const w = best(await versionsOf(p.id, typeOf(p)));
      out.push({ p, v: w }, ...await needs(w, seen));
    }
    return out;
  }
  const clash = v => (v?.dependencies ?? []).filter(x => x.dependency_type === 'incompatible' && state(x.project_id)).map(x => app.pack.items.find(same(x.project_id))?.name ?? '?');
  function entry(p, v, type, dep) {
    const f = v.files.find(f => f.primary) ?? v.files[0], before = d.add.find(a => a.id === p.id), was = before ? before.was : app.pack.items.find(same(p.id))?.path;
    return { id: p.id, name: p.title, path: `${KINDS[type]}/${f.filename}`, size: f.size, sha512: f.hashes.sha512, url: f.url, page: 'https://modrinth.com/project/' + p.slug, icon: p.icon_url ?? undefined,
      type, desc: p.description, version: v.version_number, server: type === 'mod' && p.server_side !== 'unsupported', dep, was, fresh: !was };
  }
  const put = e => { d.remove = d.remove.filter(r => !same(e.id)(r)); d.add = [...d.add.filter(a => a.id !== e.id), e]; };
  const addPage = () => guard(async () => {
    const missing = page.needs.filter(n => !n.v);
    if (missing.length) throw { code: 'needs', detail: missing.map(n => n.p.title).join(', ') };
    put(entry(page.p, page.v, page.type)); page.needs.forEach(n => put(entry(n.p, n.v, typeOf(n.p), page.p.id))); d.notes = null; d.released = null; save(); app.burst(18);
  });
  const addHit = h => guard(async () => { const p = await api('project/' + h.project_id), type = typeOf(p), v = best(await versionsOf(p.id, type)); if (!v) throw { code: 'nover', detail: p.title }; const n = await needs(v), was = page; page = { p, type, v, needs: n }; busy = false; await addPage(); page = was; if (app.failed()) throw app.failed(); });
  function drop(id) { d.add = d.add.filter(a => a.id !== id && a.dep !== id); d.remove = d.remove.filter(r => !same(id)(r)); changed(); }
  function remove(item) {
    const before = d.add.find(a => a.id === item.id);
    if (before && !before.was) return drop(item.id); // přidal jsem ho teprve teď
    if (before) item = { ...item, path: before.was };
    d.add = d.add.filter(a => a.id !== item.id); if (!d.remove.some(r => r.id === item.id)) d.remove.push({ id: item.id, name: item.name, path: item.path }); d.released = null; changed();
  }

  /* ---------- zkouška a vydání ---------- */
  /** Přepne hru správce na pack s jeho změnami, stejnou cestou jako běžná aktualizace. */
  const trial = () => guard(async () => {
    app.pack = await invoke('draft', { draft: payload() }); d.on = true; save();
    if (await app.sync()) { d.tried = d.add.map(a => a.path); if (!count()) d.on = false; save(); }
  });
  const discard = () => { const was = d.on || d.tried.length; d = { ...empty(), tried: d.tried, on: d.on }; save(); view = 'hledani'; if (was) trial(); else app.draw(); };
  function notes() {
    const w = l => (l === 'cs' ? ['Nový mod', 'Nový resource pack', 'Nový shader'] : ['New mod', 'New resource pack', 'New shader']);
    const lines = l => [
      ...d.add.filter(a => !a.dep).map(a => a.fresh ? `${w(l)[Object.keys(KINDS).indexOf(a.type)]} ${a.name}: ${a.desc}` : l === 'cs' ? `${a.name} má novou verzi ${a.version}` : `${a.name} updated to ${a.version}`),
      ...d.remove.map(r => l === 'cs' ? `${r.name} už v packu není` : `${r.name} is no longer in the pack`)];
    return { cs: lines('cs'), en: lines('en') };
  }
  async function publish() {
    const t = T(), v = nextVersion(), cs = (d.notes ?? notes().cs.join('\n')).split('\n').map(s => s.trim()).filter(Boolean);
    if (!cs.length) return app.error({ code: 'nonotes', detail: '' });
    const tested = d.on && d.add.every(a => d.tried.includes(a.path));
    const list = el('ul', {}, ...cs.map(c => el('li', { textContent: c })));
    if (!await app.confirm(t.sure(v), [list, el('p', { textContent: t.sureText, style: 'margin-top:12px' }), tested ? null : el('p', { className: 'varuj', textContent: t.untested })], t.publish)) return;
    await guard(async () => {
      app.draw();
      const released = { server: d.add.filter(a => a.server).map(a => a.id), names: d.add.filter(a => a.server).map(a => a.name), gone: [...d.remove.map(r => r.path), ...d.add.filter(a => a.was && a.was !== a.path).map(a => a.was)].filter(p => p.startsWith('mods/')).map(p => p.split('/').pop()) };
      app.pack = await invoke('publish', { draft: { ...payload(), undo: [] }, cs, en: d.notes === null ? notes().en : cs });
      d = { ...empty(), released: { ...released, version: app.pack.version } }; view = 'hledani'; save(); if (!hits) search(); app.burst(60); await app.recheck();
    });
  }
  const forServer = () => guard(async () => { await invoke('open', { target: await invoke('server_files', { folder: app.folder, ids: d.released.server }) }); });

  /* ---------- vzhled ---------- */
  const btn = (textContent, onclick, className = 'druhe') => el('button', { className, textContent, onclick, disabled: busy });
  const tag = (s, c = '') => el('span', { className: 'stitek ' + c, textContent: s });
  function action(id, add) {
    const t = T(), s = state(id);
    return s === 'pridano' ? btn(t.takeBack, () => drop(id), 'odkaz') : s === 'pryc' ? btn(t.keep, () => drop(id), 'odkaz') : s === 'vpacku' ? tag(t.inPack) : btn(t.add, add);
  }
  function hit(h) {
    const open = () => detail(h.project_id), pic = h.icon_url ? el('img', { src: h.icon_url, alt: '', loading: 'lazy' }) : el('i', { textContent: h.title[0].toUpperCase() });
    return el('div', { className: 'nalez' }, pic, el('div', {}, el('button', { className: 'jmeno', onclick: open, textContent: h.title }), el('small', { textContent: T().by(h.author) }), el('p', { textContent: h.description })),
      el('div', { className: 'volby' }, el('b', { textContent: num(h.downloads), title: T().downloads }), action(h.project_id, () => addHit(h))));
  }
  function searching() {
    const t = T(), bar = el('div', { className: 'uvod-katalog' }, d.released ? releasedBox() : null);
    if (!hits) return [bar, el('p', { className: 'prazdno', textContent: t.searching })];
    if (!hits.length) return [bar, el('p', { className: 'prazdno', textContent: t.none })];
    return [bar, ...hits.map(hit), hits.length < total ? btn(t.more, () => search(true), 'druhe dalsi') : null].filter(Boolean);
  }
  function releasedBox() {
    const t = T(), r = d.released, n = r.names.length || r.gone.length;
    return el('div', { className: 'vydano' }, el('h2', { textContent: t.released(r.version) }), el('p', { textContent: t.releasedText }),
      n ? el('p', { textContent: [r.names.length ? t.toServer(r.names.join(', ')) : '', r.gone.length ? t.fromServer(r.gone.join(', ')) : ''].filter(Boolean).join(' ') }) : null,
      el('div', { className: 'rada' }, r.names.length ? btn(t.serverFiles, forServer) : null, btn(t.ok, () => { d.released = null; changed(); }, 'odkaz')));
  }
  function project() {
    const t = T(), back = btn(t.back, () => { if (page?.back) { page = page.back; } else { view = 'hledani'; if (!hits) search(); } app.draw(); }, 'odkaz');
    if (!page) return [back, el('p', { className: 'prazdno', textContent: t.searching })];
    const { p, v, versions } = page, here = app.pack.items.find(same(p.id)), cur = d.add.find(a => a.id === p.id), file = v && (v.files.find(f => f.primary) ?? v.files[0]).filename, clashes = clash(v), s = state(p.id);
    const pick = el('select', { ariaLabel: t.version, onchange: e => guard(async () => { page.v = versions.find(x => x.id === e.target.value); page.needs = await needs(page.v); }) }, ...versions.map(x => el('option', { value: x.id, textContent: x.version_number + (x.version_type === 'release' ? '' : ` (${x.version_type})`), selected: x === v })));
    const differs = here && file !== here.path.split('/').pop();
    return [back,
      el('div', { className: 'hlava' }, p.icon_url ? el('img', { src: p.icon_url, alt: '' }) : null, el('div', {}, el('h2', { textContent: p.title }), el('p', { textContent: p.description }), el('p', { className: 'cisla' }, el('b', { textContent: num(p.downloads) }), ' ' + t.downloads + ', ', el('b', { textContent: num(p.followers) }), ' ' + t.followers))),
      v ? el('div', { className: 'rada' }, el('label', {}, t.version + ' ', pick),
        s === 'pridano' && cur.version === v.version_number ? action(p.id) : s === 'pryc' ? action(p.id) : !here || s === 'pridano' ? btn(s ? t.swap : t.add, addPage, 'hlavni') : differs ? btn(t.swap, addPage) : tag(t.inPack),
        here && !cur && s !== 'pryc' ? btn(t.remove, () => remove(here), 'odkaz') : null, btn('Modrinth', () => invoke('open', { target: 'https://modrinth.com/project/' + p.slug }), 'odkaz')) : el('p', { className: 'varuj', textContent: t.noVersion }),
      page.needs.length ? el('p', { textContent: t.needs(page.needs.map(n => n.p.title + (n.v ? '' : ` (${t.missing})`)).join(', ')) }) : null,
      clashes.length ? el('p', { className: 'varuj', textContent: t.clash(clashes.join(', ')) }) : null,
      page.type === 'mod' ? el('p', { className: 'tise', textContent: p.server_side === 'unsupported' ? t.clientOnly : t.alsoServer }) : el('p', { className: 'tise', textContent: t.turnOn }),
      p.gallery?.length ? el('div', { className: 'galerie', tabIndex: 0 }, ...p.gallery.slice(0, 12).map(g => el('img', { src: g.url, alt: g.title ?? '', loading: 'lazy' }))) : null,
      el('div', { className: 'popis' }, ...safe(marked.parse(p.body ?? '', { async: false }), el, u => { const m = u.match(/^https:\/\/modrinth\.com\/(?:mod|resourcepack|shader|project)\/([\w-]+)/); m ? detail(m[1]) : invoke('open', { target: u }); }))].filter(Boolean);
  }
  function changes() {
    const t = T(), line = (name, sub, tags, id) => el('div', { className: 'zmena' }, el('div', {}, el('strong', { textContent: name }), el('small', { textContent: sub })), ...tags, btn(t.takeBack, () => drop(id), 'odkaz'));
    if (!count()) return [btn(t.back, () => { view = 'hledani'; app.draw(); }, 'odkaz'), el('p', { className: 'prazdno', textContent: t.noChanges })];
    const area = el('textarea', { id: 'poznamky', value: d.notes ?? notes().cs.join('\n'), rows: Math.min(8, count() + 2), oninput: e => { d.notes = e.target.value; save(); } });
    return [btn(t.back, () => { view = 'hledani'; app.draw(); }, 'odkaz'), el('h2', { textContent: t.draftTitle(nextVersion()) }),
      ...d.add.map(a => line(a.name, `${a.version}${a.dep ? ', ' + t.library : ''}`, [a.type === 'mod' ? tag(a.server ? t.server : t.players, a.server ? 'server' : '') : null, tag(a.fresh ? t.new : t.update, 'plus')].filter(Boolean), a.id)), ...d.remove.map(r => line(r.name, r.path.split('/').pop(), [tag(t.goes, 'minus')], r.id)),
      el('label', { className: 'poznamky', htmlFor: 'poznamky' }, t.notes, el('small', { textContent: t.notesText })), area,
      el('div', { className: 'rada' }, btn(busy ? t.working : t.publish, publish, 'hlavni'), btn(t.trial, trial), btn(t.discard, discard, 'odkaz')), el('p', { className: 'tise', textContent: t.trialText })];
  }

  let timer;
  return {
    get key() { return ['katalog', view, view === 'stranka' ? page?.open : list, view === 'hledani' && !!hits].join(); }, get view() { return view; }, get text() { return text; }, count, remove, state, drop,
    get kind() { return kind; }, get sort() { return sort; },
    set kind(k) { kind = k; view = 'hledani'; search(); }, set sort(s) { sort = s; search(); },
    type(s) { text = s; view = 'hledani'; clearTimeout(timer); timer = setTimeout(search, 300); },
    open() { if (!hits && view === 'hledani') search(); }, show(v) { view = v; app.draw(); }, detail,
    nodes: () => view === 'stranka' ? project() : view === 'zmeny' ? changes() : searching(),
    /** Po spuštění naváže na rozdělanou zkoušku. */
    async resume() { if (d.on) app.pack = await invoke('draft', { draft: payload() }); },
  };
}
