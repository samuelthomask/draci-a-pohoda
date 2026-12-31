// Krčma v noci. Každý bod má barvu a sklon, světlo lucerny se počítá znovu pro každý snímek.
export const W = 104, H = 232;
const N = W * H;
const albedo = new Uint8Array(N * 3), nx = new Float32Array(N), ny = new Float32Array(N);
const drak = { albedo: new Uint8Array(N * 3), nx: new Float32Array(N), ny: new Float32Array(N), on: new Uint8Array(N) };
let layer = null;
const FLOOR = 184, HOOK = [52, 12], CHAIN = 82;
const hex = c => [1, 3, 5].map(i => parseInt(c.slice(i, i + 2), 16));
const rand = (x, y) => { const s = Math.sin(x * 127.1 + y * 311.7) * 43758.5; return s - Math.floor(s); };

function put(x, y, c, a = 0, b = 0) {
  x |= 0; y |= 0;
  if (x < 0 || y < 0 || x >= W || y >= H) return;
  const i = y * W + x, l = layer ?? { albedo, nx, ny }; l.albedo.set(c, i * 3); l.nx[i] = a; l.ny[i] = b; if (layer) layer.on[i] = 1;
}
function blob(cx, cy, rx, ry, color, turn = 0) {
  const c = hex(color), s = Math.sin(turn), k = Math.cos(turn), r = Math.max(rx, ry);
  for (let y = Math.floor(cy - r); y <= cy + r; y++) for (let x = Math.floor(cx - r); x <= cx + r; x++) {
    const u = ((x - cx) * k + (y - cy) * s) / rx, v = (-(x - cx) * s + (y - cy) * k) / ry;
    if (u * u + v * v <= 1) put(x, y, c, u * k - v * s, u * s + v * k);
  }
}

function build() {
  const wood = ['#6b4a33', '#5f412d', '#735138'].map(hex);
  for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) {
    if (y < FLOOR) {
      const plank = Math.floor(x / 13), seam = x % 13 === 0, c = wood[plank % 3], g = rand(plank, Math.floor(y / 7) + x * .3 | 0) * 16 - 8;
      put(x, y, c.map(v => (seam ? v * .45 : v + g)), seam ? .7 : 0, 0);
    } else {
      const row = Math.floor((y - FLOOR) / 8), seam = (y - FLOOR) % 8 === 0, joint = (x + row * 37) % 52 === 0;
      put(x, y, hex('#4e3728').map(v => (seam || joint ? v * .5 : v + rand(x >> 3, row) * 14)), 0, -.55);
    }
  }
  for (let y = 0; y < 12; y++) for (let x = 0; x < W; x++) put(x, y, hex('#3f2b20').map(v => v + rand(x >> 2, y) * 10), 0, y > 8 ? .8 : 0);
  // Štít s lebkou jako na ploutvi, na stěně vlevo.
  blob(21, 62, 14, 14, '#7a5a38'); blob(21, 62, 12, 12, '#7f3a30'); blob(21, 62, 3.5, 3.5, '#a7a394');
  // Sud a korbel.
  for (let y = 142; y < 192; y++) for (let x = 78; x < 104; x++) {
    const u = (x - 91) / 13, bulge = Math.sin((y - 142) / 50 * Math.PI) * 2; if (Math.abs(x - 91) > 11 + bulge) continue;
    const band = y % 20 < 3; put(x, y, hex(band ? '#6f7478' : (x % 6 ? '#8a5c34' : '#6d4526')), u, 0);
  }
  for (let x = 80; x < 103; x++) for (let y = 139; y < 143; y++) put(x, y, hex('#9a6c40'), 0, -.8);
  for (let y = 127; y < 139; y++) for (let x = 86; x < 96; x++) put(x, y, hex(y < 130 ? '#efe3c4' : '#a9773f'), (x - 91) / 5, 0);
  for (let y = 130; y < 137; y++) { put(97, y, hex('#a9773f')); if (y === 130 || y === 136) put(96, y, hex('#a9773f')); }

  layer = drak;
  const S = '#39435a', D = '#2c3549';
  // Ocas s jednou červenou ploutví, tělo, složená křídla.
  for (let i = 0; i <= 40; i++) { const t = i / 40; blob(70 + Math.sin(t * 2.6) * 22, 200 + t * 20, 8 - t * 5, 7 - t * 4, D); }
  blob(90, 214, 10, 5, S, .5); blob(84, 223, 14, 6, '#c8412f', -.3); blob(83, 223, 3, 2.6, '#d9d2bd'); put(82, 223, hex('#5c1d16')); put(84, 223, hex('#5c1d16'));
  blob(60, 192, 34, 19, S); blob(72, 184, 25, 13, D, .35); blob(34, 188, 21, 12, D, -.4);
  for (let i = 0; i < 7; i++) blob(52 + i * 6, 174 + i * i * .35, 2, 3, S);
  // Hlava, uši, tlapky.
  blob(20, 189, 4, 11, D, -.75); blob(58, 189, 4, 11, D, .75); blob(27, 185, 3, 8, S, -.35); blob(51, 185, 3, 8, S, .35);
  blob(39, 204, 21, 14, S); blob(39, 210, 17, 8, '#414c66');
  put(35, 209, hex('#141a26')); put(43, 209, hex('#141a26'));
  for (let x = 30; x < 49; x++) put(x, 214 + (Math.abs(x - 39) < 6 ? 1 : 0), hex('#232a3a'));
  blob(20, 217, 9, 4.5, S); blob(58, 217, 9, 4.5, S);
  layer = null;
}
build();

const LANTERN = [
  '......kkkkk......', '.....k.....k.....', '......kkkkk......', '....kiiiiiiiik...', '..kkkkkkkkkkkkkk.', '..kigggggggggik..'.replace(' ', ''),
  '..kiggffffffggik.', '..kiggfFFFFfggik.', '..kiggfFWWFfggik.', '..kiggfFWWFfggik.', '..kiggfFWWFfggik.', '..kiggfFWWFfggik.', '..kiggfFFFFfggik.', '..kigggffffgggik.', '..kiggggggggggik.', '..kkkkkkkkkkkkkk.', '....kiiiiiiiik...', '.....kkkkkkkk....'];
const PAL = { k: hex('#3a3f45'), i: hex('#6a7178') };

export const lamp = swing => [HOOK[0] + Math.sin(swing) * CHAIN, HOOK[1] + Math.cos(swing) * CHAIN + 9];
const Z = ['####', '..#.', '.#..', '####'];

/** light 0–1 jak hoří lucerna, eyes 0–1 otevření očí, look [-1..1, -1..1], t v sekundách, swing úhel lucerny, breath 0–1 nádech, sparks jiskry [x, y, síla], sleep 0–1 spánek. */
export function render(out, { t, light, eyes, look, swing = .1, breath = 0, sparks = [], sleep = 0 }) {
  const lx = HOOK[0] + Math.sin(swing) * CHAIN, ly = HOOK[1] + Math.cos(swing) * CHAIN + 9;
  const flick = 1 + Math.sin(t * 9.1) * .035 + Math.sin(t * 23.7) * .025, reach = (30 + light * 165) * flick, power = light * 1.32 * flick;
  for (let y = 0, i = 0; y < H; y++) for (let x = 0; x < W; x++, i++) {
    // Nádech natáhne draka od podlahy nahoru.
    const sy = y < 168 ? -1 : Math.round(224 - (224 - y) / (1 + breath * .05)), s = sy < 0 || y > 223 ? i : sy * W + x;
    const D = (sy >= 0 && drak.on[s]) ? drak : null, A = D?.albedo ?? albedo, k = D ? s : i;
    const dx = lx - x, dy = ly - y, d = Math.hypot(dx, dy) || 1, z = 24, len = Math.hypot(d, z);
    const facing = Math.max(0, ((D?.nx ?? nx)[k] * dx + (D?.ny ?? ny)[k] * dy + .62 * z) / len + .28);
    let l = power * facing * Math.max(0, 1 - d / reach) ** 1.25;
    // Stupňované světlo s jemným rozptylem drží vzhled z kostiček.
    l = Math.floor(l * 9 + ((x + y * 2) % 4) / 4) / 9;
    const o = i * 4, a = k * 3;
    out[o] = A[a] * (.13 + l * 1.45); out[o + 1] = A[a + 1] * (.2 + l * 1.16); out[o + 2] = A[a + 2] * (.27 + l * .8); out[o + 3] = 255;
  }
  const px = (x, y, r, g, b) => { x = Math.round(x); y = Math.round(y); if (x < 0 || y < 0 || x >= W || y >= H) return; const o = (y * W + x) * 4; out[o] = r; out[o + 1] = g; out[o + 2] = b; };
  for (let k = 0; k < CHAIN; k++) { const c = k % 3 ? 74 : 40; px(HOOK[0] + Math.sin(swing) * k, HOOK[1] + Math.cos(swing) * k, c, c + 5, c + 9); }
  const f = Math.max(.12, light) * flick;
  LANTERN.forEach((row, r) => [...row].forEach((ch, q) => {
    if (ch === '.') return;
    const x = lx + q - 8, y = ly + r - 9;
    if (PAL[ch]) return px(x, y, ...PAL[ch].map(v => v * (.55 + light * .5)));
    const heat = { g: .35, f: .62, F: .85, W: 1 }[ch] * f;
    px(x, y, 60 + heat * 215, 38 + heat * heat * 205, 28 + heat ** 3 * 150);
  }));
  const ey = 203 - Math.round(breath * 1.05);
  for (const [ex, side] of [[29, -1], [49, 1]]) {
    const open = Math.round(eyes * 4);
    for (let v = -4; v <= 4; v++) for (let u = -4; u <= 4; u++) {
      if (u * u / 18 + v * v / 17 > 1) continue;
      const lid = Math.abs(v + side * u * -.12) > open;
      if (lid) { if (open === 0 && v === 1) px(ex + u, ey, 18, 23, 34); continue; }
      const pu = u - Math.round(look[0] * 1.6), pv = v - Math.round(look[1] * 1.2), slit = light > .6 ? 0 : 1;
      if (Math.abs(pu) <= slit && Math.abs(pv) <= 3) px(ex + u, ey + v, 12, 18, 16);
      else if (pu === -2 && pv === -2) px(ex + u, ey + v, 240, 255, 214);
      else { const s = 1 - (v + 4) / 16; px(ex + u, ey + v, 158 * s, 216 * s, 66 * s); }
    }
  }
  for (const [x, y, p] of sparks) {
    const X = Math.round(x), Y = Math.round(y); if (X < 0 || Y < 0 || X >= W || Y >= H) continue;
    const o = (Y * W + X) * 4; out[o] += 255 * p; out[o + 1] += 150 * p; out[o + 2] += 50 * p;
  }
  if (sleep > .5) for (let n = 0; n < 3; n++) {
    const f = (t * .28 + n / 3) % 1, zx = 58 + f * 16 + Math.sin(f * 7 + n) * 2, zy = 184 - f * 34, a = Math.sin(f * Math.PI) * sleep;
    Z.forEach((r, v) => [...r].forEach((c, u) => { const X = Math.round(zx) + u, Y = Math.round(zy) + v; if (c === '#' && X < W) { const o = (Y * W + X) * 4; for (let q = 0; q < 3; q++) out[o + q] += ([243, 234, 211][q] - out[o + q]) * a * .8; } }));
  }
  return out;
}
