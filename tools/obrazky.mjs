// Ikona ze stejné scény, jakou kreslí aplikace.
import fs from 'fs'; import zlib from 'zlib'; import { render, W, H } from '../ui/scena.js';
const D = 'src-tauri/icons/';
const png = (w, h, rgba) => {
  const crc = b => { const c = Buffer.alloc(4); c.writeUInt32BE(zlib.crc32(b) >>> 0); return c; };
  const part = (t, d) => { const l = Buffer.alloc(4); l.writeUInt32BE(d.length); const b = Buffer.concat([Buffer.from(t), d]); return Buffer.concat([l, b, crc(b)]); };
  const head = Buffer.alloc(13); head.writeUInt32BE(w, 0); head.writeUInt32BE(h, 4); head.set([8, 6, 0, 0, 0], 8);
  const raw = Buffer.alloc((w * 4 + 1) * h); for (let y = 0; y < h; y++) Buffer.from(rgba.buffer, rgba.byteOffset + y * w * 4, w * 4).copy(raw, y * (w * 4 + 1) + 1);
  return Buffer.concat([Buffer.from('89504e470d0a1a0a', 'hex'), part('IHDR', head), part('IDAT', zlib.deflateSync(raw)), part('IEND', Buffer.alloc(0))]);
};
const full = render(new Uint8ClampedArray(W * H * 4), { t: 0, light: 1, eyes: 1, look: [0, 0] });
const at = (x, y) => { const o = (Math.min(H - 1, y | 0) * W + Math.min(W - 1, x | 0)) * 4; return [full[o], full[o + 1], full[o + 2]]; };
fs.writeFileSync(D + 'scena.png', png(W, H, full));
// Ikona: hlava draka v zaobleném čtverci.
const S = 1024, icon = new Uint8ClampedArray(S * S * 4), q = 48, u = S / q;
for (let y = 0; y < S; y++) for (let x = 0; x < S; x++) {
  const gx = Math.floor(x / u), gy = Math.floor(y / u), e = Math.min(gx, q - 1 - gx), v = Math.min(gy, q - 1 - gy);
  if (e + v < 5) continue;
  icon.set([...at(15 + gx, 177 + gy), 255], (y * S + x) * 4);
}
fs.writeFileSync(D + 'icon.png', png(S, S, icon));
