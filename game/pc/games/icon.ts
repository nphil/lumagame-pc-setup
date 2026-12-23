// The icon inside a Windows program, as a PNG.
import fs from "node:fs";
import zlib from "node:zlib";

const PNG = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
const RESOURCES = 2;
const ICON = 3;
const ICON_GROUP = 14;
/** A program's resources can hold the whole game; the icon tables are in the first part of them. */
const MOST_READ = 64 * 1024 * 1024;

/** The largest icon `program` carries; nothing when it has none, or one in a form this does not read. */
export function programIcon(program: string): Buffer | undefined {
  let fd: number | undefined;
  try {
    fd = fs.openSync(program, "r");
    return icon(fd);
  } catch {
    return undefined;
  } finally {
    if (fd !== undefined) fs.closeSync(fd);
  }
}

function icon(fd: number): Buffer | undefined {
  const read = (at: number, length: number) => {
    const bytes = Buffer.alloc(length);
    return bytes.subarray(0, fs.readSync(fd, bytes, 0, length, at));
  };
  const start = read(0, 64);
  if (start.toString("latin1", 0, 2) !== "MZ") return;
  const pe = start.readUInt32LE(0x3c);
  const head = read(pe, 4096);
  if (head.toString("latin1", 0, 4) !== "PE\0\0") return;
  const sections = head.readUInt16LE(6);
  const optional = head.readUInt16LE(20);
  const directories = 24 + (head.readUInt16LE(24) === 0x20b ? 112 : 96);
  const address = head.readUInt32LE(directories + RESOURCES * 8);
  if (!address) return;
  const section = Array.from({ length: sections }, (_, i) => 24 + optional + i * 40)
    .map((at) => ({ size: head.readUInt32LE(at + 8), address: head.readUInt32LE(at + 12), stored: head.readUInt32LE(at + 16), at: head.readUInt32LE(at + 20) }))
    .find((s) => address >= s.address && address < s.address + Math.max(s.size, s.stored));
  if (!section) return;
  const skip = address - section.address;
  const data = read(section.at + skip, Math.min(section.stored - skip, MOST_READ));

  // Three levels: the kind of resource, its number, its language.
  const entries = (table: number) =>
    Array.from({ length: data.readUInt16LE(table + 12) + data.readUInt16LE(table + 14) }, (_, i) => ({
      id: data.readUInt32LE(table + 16 + i * 8),
      to: data.readUInt32LE(table + 20 + i * 8) & 0x7fffffff,
    }));
  const kind = (id: number) => entries(0).find((e) => e.id === id)?.to;
  const content = (number: number) => {
    const at = entries(number)[0]!.to;
    const from = data.readUInt32LE(at) - address;
    return data.subarray(from, from + data.readUInt32LE(at + 4));
  };
  const [groups, icons] = [kind(ICON_GROUP), kind(ICON)];
  if (groups === undefined || icons === undefined) return;
  // Windows shows the first group.
  const group = content(entries(groups)[0]!.to);
  const best = Array.from({ length: group.readUInt16LE(4) }, (_, i) => 6 + i * 14)
    .map((at) => ({ side: group[at] || 256, bits: group.readUInt16LE(at + 6), id: group.readUInt16LE(at + 12) }))
    .sort((a, b) => b.side - a.side || b.bits - a.bits)[0];
  const at = best && entries(icons).find((e) => e.id === best.id)?.to;
  if (at === undefined) return;
  const picture = content(at);
  return picture.subarray(0, 8).equals(PNG) ? Buffer.from(picture) : fromBitmap(picture);
}

/** An icon's bitmap: 32 bits a pixel, blue first, the lowest row first, its height counted twice for the mask that follows. */
function fromBitmap(bitmap: Buffer): Buffer | undefined {
  const [header, width, height, bits] = [bitmap.readUInt32LE(0), bitmap.readInt32LE(4), bitmap.readInt32LE(8) / 2, bitmap.readUInt16LE(14)];
  if (bits !== 32 || width < 1 || height < 1 || width > 1024 || height > 1024) return;
  const pixels = bitmap.subarray(header, header + width * height * 4);
  // Older icons leave the fourth byte empty and mean opaque.
  const opaque = !pixels.some((byte, at) => at % 4 === 3 && byte !== 0);
  const rows = Buffer.alloc((width * 4 + 1) * height);
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const from = ((height - 1 - y) * width + x) * 4;
      const to = y * (width * 4 + 1) + 1 + x * 4;
      rows[to] = pixels[from + 2]!;
      rows[to + 1] = pixels[from + 1]!;
      rows[to + 2] = pixels[from]!;
      rows[to + 3] = opaque ? 255 : pixels[from + 3]!;
    }
  }
  const size = Buffer.alloc(13);
  size.writeUInt32BE(width, 0);
  size.writeUInt32BE(height, 4);
  size.set([8, 6, 0, 0, 0], 8);
  return Buffer.concat([PNG, chunk("IHDR", size), chunk("IDAT", zlib.deflateSync(rows)), chunk("IEND", Buffer.alloc(0))]);
}

function chunk(name: string, body: Buffer): Buffer {
  const named = Buffer.concat([Buffer.from(name, "latin1"), body]);
  const out = Buffer.alloc(8 + named.length);
  out.writeUInt32BE(body.length, 0);
  named.copy(out, 4);
  out.writeUInt32BE(Bun.hash.crc32(named), 4 + named.length);
  return out;
}
