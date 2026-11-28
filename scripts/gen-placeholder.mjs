// Gera o pet placeholder (pixel art 32x32) como spritesheet PNG, sem dependências.
//
//   node scripts/gen-placeholder.mjs
//
// Saída:
//   public/pet/sheet.png  -> 8 frames lado a lado (256x32), olhando para a ESQUERDA
//   app-icon.png          -> ícone 512x512 (use `npx tauri icon app-icon.png`)
//
// Para trocar pelo sprite definitivo basta substituir sheet.png (mesma grade de
// frames) e ajustar public/pet/pet.json.
//
// Frames: 0 parado | 1 andando A | 2 andando B | 3 sentado | 4 dormindo
//         5 falando (acenando) | 6 no ar (arrastado/caindo) | 7 piscando

import { deflateSync } from "node:zlib";
import { mkdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const FW = 32;
const FH = 32;

const PAL = {
  o: [61, 39, 51], //   contorno
  b: [246, 166, 92], // corpo
  s: [222, 128, 70], // sombra
  l: [255, 222, 176], // barriga / ponta do rabo
  e: [43, 26, 36], //   olho
  w: [255, 255, 255], // brilho
  p: [255, 145, 165], // bochecha / orelha interna
  m: [140, 48, 70], //  boca aberta
  z: [120, 150, 220], // "zzz"
};

function frame() {
  const px = new Array(FW * FH).fill(null);
  const set = (x, y, c) => {
    x = Math.round(x);
    y = Math.round(y);
    if (x >= 0 && y >= 0 && x < FW && y < FH) px[y * FW + x] = c;
  };
  const get = (x, y) => (x >= 0 && y >= 0 && x < FW && y < FH ? px[y * FW + x] : null);
  const api = {
    px,
    set,
    rect(x, y, w, h, c) {
      for (let j = 0; j < h; j++) for (let i = 0; i < w; i++) set(x + i, y + j, c);
    },
    ellipse(cx, cy, rx, ry, c) {
      for (let y = 0; y < FH; y++)
        for (let x = 0; x < FW; x++) {
          const dx = (x + 0.5 - cx) / rx;
          const dy = (y + 0.5 - cy) / ry;
          if (dx * dx + dy * dy <= 1) set(x, y, c);
        }
    },
    // Orelha triangular com a ponta em (tx, ty), altura h.
    ear(tx, ty, h, c, inner) {
      for (let i = 0; i < h; i++) {
        api.rect(tx - Math.floor(i / 2), ty + i, 1 + 2 * Math.floor(i / 2) + (i % 2), 1, c);
      }
      if (inner) api.rect(tx, ty + 2, 1, h - 2, inner);
    },
    // Contorno automático em volta de tudo que foi desenhado.
    outline() {
      const add = [];
      for (let y = 0; y < FH; y++)
        for (let x = 0; x < FW; x++) {
          if (get(x, y)) continue;
          if (get(x - 1, y) || get(x + 1, y) || get(x, y - 1) || get(x, y + 1)) add.push([x, y]);
        }
      for (const [x, y] of add) set(x, y, "o");
    },
  };
  return api;
}

// ---------------------------------------------------------------- partes

function body(f, { cy = 20, rx = 10, ry = 8.5, earDrop = 0 } = {}) {
  const top = cy - ry;
  f.ear(10, top - 4 + earDrop, 6, "b", "p");
  f.ear(20, top - 4 + earDrop, 6, "b", "p");
  f.ellipse(16, cy, rx, ry, "b");
  f.ellipse(16, cy + 2, rx - 1, ry - 2, "b");
  f.ellipse(19, cy + ry - 2, rx - 3, 2, "s"); // sombra embaixo/atrás
  f.ellipse(13, cy + 3, 5, 3.6, "l"); // barriga (pra frente = esquerda)
}

function tailUp(f, cy = 20) {
  f.ellipse(27, cy - 3, 2.2, 4.5, "b");
  f.rect(26, cy - 8, 2, 2, "l");
}

function face(f, { y = 18, eyes = "open", mouth = "smile" } = {}) {
  // Rosto deslocado para a esquerda (direção em que olha).
  const ex1 = 9;
  const ex2 = 16;
  if (eyes === "open") {
    f.rect(ex1, y, 2, 3, "e");
    f.rect(ex2, y, 2, 3, "e");
    f.set(ex1, y, "w");
    f.set(ex2, y, "w");
  } else if (eyes === "wide") {
    f.rect(ex1 - 1, y - 1, 3, 3, "e");
    f.rect(ex2, y - 1, 3, 3, "e");
    f.set(ex1, y, "w");
    f.set(ex2 + 1, y, "w");
  } else {
    // fechados
    f.rect(ex1 - 1, y + 1, 3, 1, "e");
    f.rect(ex2, y + 1, 3, 1, "e");
  }
  f.rect(ex1 - 2, y + 3, 2, 1, "p");
  f.rect(ex2 + 2, y + 3, 2, 1, "p");
  if (mouth === "smile") {
    f.set(12, y + 3, "e");
    f.set(13, y + 4, "e");
    f.set(14, y + 3, "e");
  } else if (mouth === "open") {
    f.rect(12, y + 3, 3, 2, "m");
    f.set(12, y + 3, "e");
    f.set(14, y + 3, "e");
  } else if (mouth === "o") {
    f.rect(12, y + 3, 2, 2, "m");
  }
}

// ---------------------------------------------------------------- frames

function stand(blink = false) {
  const f = frame();
  tailUp(f);
  f.rect(10, 27, 4, 3, "s");
  f.rect(18, 27, 4, 3, "s");
  body(f);
  f.outline();
  face(f, { eyes: blink ? "closed" : "open" });
  return f;
}

function walk(phase) {
  const f = frame();
  const bob = phase === 0 ? -1 : 0;
  tailUp(f, 20 + bob);
  if (phase === 0) {
    f.rect(7, 27, 4, 3, "s"); // pé da frente adiantado
    f.rect(20, 27, 4, 3, "s");
  } else {
    f.rect(12, 27, 4, 3, "s");
    f.rect(16, 27, 4, 3, "s");
  }
  body(f, { cy: 20 + bob });
  f.outline();
  face(f, { y: 18 + bob });
  return f;
}

function sit() {
  const f = frame();
  f.ellipse(25, 28, 5, 2, "b"); // rabo enrolado no chão
  f.rect(27, 27, 3, 1, "l");
  body(f, { cy: 22, rx: 10.5, ry: 7.5 });
  f.rect(8, 28, 4, 2, "s"); // patinhas pra frente
  f.rect(13, 28, 4, 2, "s");
  f.outline();
  face(f, { y: 20 });
  return f;
}

function sleep() {
  const f = frame();
  f.ellipse(27, 27, 3, 2, "b");
  f.ear(10, 17, 4, "b");
  f.ear(19, 17, 4, "b");
  f.ellipse(16, 25.5, 12, 5.5, "b");
  f.ellipse(18, 28, 9, 2, "s");
  f.outline();
  face(f, { y: 23, eyes: "closed", mouth: "none" });
  // zZ
  const z = (x, y, s) => {
    f.rect(x, y, s, 1, "z");
    for (let i = 1; i < s - 1; i++) f.set(x + s - 1 - i, y + i, "z");
    f.rect(x, y + s - 1, s, 1, "z");
  };
  z(22, 9, 3);
  z(26, 3, 4);
  return f;
}

function talk() {
  const f = frame();
  tailUp(f);
  f.rect(10, 27, 4, 3, "s");
  f.rect(18, 27, 4, 3, "s");
  body(f);
  f.ellipse(5, 15, 2.2, 2.6, "b"); // patinha acenando
  f.rect(6, 17, 2, 2, "b");
  f.outline();
  face(f, { eyes: "open", mouth: "open" });
  return f;
}

function air() {
  const f = frame();
  f.ellipse(27, 22, 2, 4, "b"); // rabo pra baixo
  f.rect(11, 25, 3, 5, "s"); // pernas penduradas
  f.rect(19, 25, 3, 5, "s");
  body(f, { cy: 18, earDrop: 1 });
  f.ellipse(5, 11, 2, 2.5, "b"); // bracinhos pra cima
  f.ellipse(27, 11, 2, 2.5, "b");
  f.outline();
  face(f, { y: 16, eyes: "wide", mouth: "o" });
  return f;
}

const frames = [stand(), walk(0), walk(1), sit(), sleep(), talk(), air(), stand(true)];

// ---------------------------------------------------------------- PNG

const CRC_TABLE = new Uint32Array(256).map((_, n) => {
  let c = n;
  for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
  return c >>> 0;
});
function crc32(buf) {
  let c = 0xffffffff;
  for (const b of buf) c = CRC_TABLE[(c ^ b) & 0xff] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}
function chunk(type, data) {
  const len = Buffer.alloc(4);
  len.writeUInt32BE(data.length);
  const td = Buffer.concat([Buffer.from(type, "ascii"), data]);
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(td));
  return Buffer.concat([len, td, crc]);
}
function png(width, height, rgba) {
  const raw = Buffer.alloc((width * 4 + 1) * height);
  for (let y = 0; y < height; y++) {
    raw[y * (width * 4 + 1)] = 0;
    rgba.copy(raw, y * (width * 4 + 1) + 1, y * width * 4, (y + 1) * width * 4);
  }
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(width, 0);
  ihdr.writeUInt32BE(height, 4);
  ihdr[8] = 8; // bit depth
  ihdr[9] = 6; // RGBA
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk("IHDR", ihdr),
    chunk("IDAT", deflateSync(raw)),
    chunk("IEND", Buffer.alloc(0)),
  ]);
}

function paint(target, tw, f, ox, oy, scale) {
  for (let y = 0; y < FH; y++)
    for (let x = 0; x < FW; x++) {
      const c = f.px[y * FW + x];
      if (!c) continue;
      const [r, g, b] = PAL[c];
      for (let j = 0; j < scale; j++)
        for (let i = 0; i < scale; i++) {
          const o = ((oy + y * scale + j) * tw + ox + x * scale + i) * 4;
          target[o] = r;
          target[o + 1] = g;
          target[o + 2] = b;
          target[o + 3] = 255;
        }
    }
}

const sheetW = FW * frames.length;
const sheet = Buffer.alloc(sheetW * FH * 4);
frames.forEach((f, i) => paint(sheet, sheetW, f, i * FW, 0, 1));
mkdirSync(join(root, "public", "pet"), { recursive: true });
writeFileSync(join(root, "public", "pet", "sheet.png"), png(sheetW, FH, sheet));

// Ícone: frame "parado" ampliado 16x em 512x512.
const icon = Buffer.alloc(512 * 512 * 4);
paint(icon, 512, frames[0], 0, 0, 16);
writeFileSync(join(root, "app-icon.png"), png(512, 512, icon));

// Prévia ampliada (para conferir a arte).
const prevScale = 6;
const preview = Buffer.alloc(sheetW * prevScale * FH * prevScale * 4);
for (let i = 0; i < preview.length; i += 4) {
  preview[i] = 236;
  preview[i + 1] = 236;
  preview[i + 2] = 240;
  preview[i + 3] = 255;
}
frames.forEach((f, i) => paint(preview, sheetW * prevScale, f, i * FW * prevScale, 0, prevScale));
writeFileSync(join(root, "scripts", "preview.png"), png(sheetW * prevScale, FH * prevScale, preview));

console.log(`ok: ${frames.length} frames -> public/pet/sheet.png, app-icon.png, scripts/preview.png`);
