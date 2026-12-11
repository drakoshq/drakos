// Profile pictures are shrunk here, before they reach the vault: a square of
// 256 px (or 128 px if that won't fit) under the vault's 64 KB limit.

export const NOT_AN_IMAGE = "That file isn't an image";
const MAX_BYTES = 65_536;

const readAsDataUrl = (file: Blob) =>
  new Promise<string>((resolve, reject) => {
    const r = new FileReader();
    r.onload = () => resolve(r.result as string);
    r.onerror = () => reject(r.error);
    r.readAsDataURL(file);
  });

/** Decoded size of a base64 data URL, in bytes. */
const bytesOf = (url: string) => {
  const b64 = url.slice(url.indexOf(",") + 1);
  return Math.floor((b64.length * 3) / 4) - (b64.endsWith("==") ? 2 : b64.endsWith("=") ? 1 : 0);
};

/** Returns a WebP (or JPEG, where WebP can't be written) data URL under 64 KB. */
export async function shrinkPicture(file: Blob): Promise<string> {
  // A data URL, not a blob: URL: the app's content policy only allows data: images.
  const img = new Image();
  try {
    img.src = await readAsDataUrl(file);
    await img.decode();
  } catch {
    throw new Error(NOT_AN_IMAGE);
  }
  const w = img.naturalWidth;
  const h = img.naturalHeight;
  if (!w || !h) throw new Error(NOT_AN_IMAGE);
  const side = Math.min(w, h);
  const canvas = document.createElement("canvas");
  const g = canvas.getContext("2d");
  if (!g) throw new Error(NOT_AN_IMAGE);
  let type = "image/webp";
  for (const size of [256, 128]) {
    canvas.width = canvas.height = size;
    for (let q = 0.85; q >= 0.499; q -= 0.05) {
      g.clearRect(0, 0, size, size);
      // JPEG has no transparency: give see-through pictures a plain backing.
      if (type === "image/jpeg") {
        g.fillStyle = "#fff";
        g.fillRect(0, 0, size, size);
      }
      g.drawImage(img, (w - side) / 2, (h - side) / 2, side, side, 0, 0, size, size);
      const url = canvas.toDataURL(type, q);
      if (!url.startsWith(`data:${type};`)) {
        // This engine can't write WebP (Safari's): use JPEG from here on.
        type = "image/jpeg";
        q += 0.05;
        continue;
      }
      if (bytesOf(url) <= MAX_BYTES) return url;
    }
  }
  throw new Error("Use a PNG, JPEG or WebP under 64 KB");
}
