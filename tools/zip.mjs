// Přepíše zip bez vybraných souborů a s normálními lomítky. Dělá přesně totéž co rebuild() v engine.rs.
export const names = b => entries(b).map(e => e.name);
function entries(b) {
  const o = b.lastIndexOf(Buffer.from('504b0506', 'hex')), out = [];
  for (let p = b.readUInt32LE(o + 16), n = b.readUInt16LE(o + 10); n--;) {
    const l = b.readUInt16LE(p + 28);
    out.push({ at: p, raw: b.subarray(p + 46, p + 46 + l), name: b.toString('utf8', p + 46, p + 46 + l).replaceAll('\\', '/') });
    p += 46 + l + b.readUInt16LE(p + 30) + b.readUInt16LE(p + 32);
  }
  return out;
}
export function rebuild(b, drop) {
  const body = [], dir = []; let at = 0;
  for (const e of entries(b)) {
    if (drop.includes(e.name)) continue;
    const name = Buffer.from(e.raw.map(c => c === 92 ? 47 : c)), local = b.readUInt32LE(e.at + 42), size = b.readUInt32LE(e.at + 20);
    const from = local + 30 + b.readUInt16LE(local + 26) + b.readUInt16LE(local + 28);
    const mid = Buffer.from(b.subarray(e.at + 8, e.at + 28)); mid.writeUInt16LE(mid.readUInt16LE(0) & ~8, 0);
    const len = Buffer.alloc(4); len.writeUInt16LE(name.length, 0);
    body.push(Buffer.from('504b03041400', 'hex'), mid, len, name, b.subarray(from, from + size));
    const tail = Buffer.alloc(14); tail.writeUInt32LE(at, 10);
    dir.push(Buffer.from('504b010214001400', 'hex'), mid, len, tail, name); at += 30 + name.length + size;
  }
  const d = Buffer.concat(dir), end = Buffer.alloc(22), n = dir.length / 5; end.writeUInt32LE(0x06054b50, 0); end.writeUInt16LE(n, 8); end.writeUInt16LE(n, 10); end.writeUInt32LE(d.length, 12); end.writeUInt32LE(at, 16);
  return Buffer.concat([...body, d, end]);
}
