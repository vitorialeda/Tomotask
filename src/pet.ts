// Janela do pet: só desenha o frame que o núcleo em Rust mandar.
// Toda a lógica (movimento, estados, física) fica em src-tauri/src/pet.rs.
import { listen } from "@tauri-apps/api/event";
import { disableContextMenu } from "./types";

interface FramePayload {
  frame: number;
  /** true = olhando para a direita (a arte é desenhada olhando para a esquerda) */
  flip: boolean;
  visible: boolean;
  /** centésimos: >0 achata e alarga (impacto), <0 estica para cima */
  squash: number;
}

disableContextMenu();

const canvas = document.querySelector("canvas")!;
const ctx = canvas.getContext("2d")!;

const cfg: { frameWidth: number; frameHeight: number; scale?: number } = await fetch("/pet/pet.json").then((r) =>
  r.json(),
);
const sheet = new Image();
sheet.src = "/pet/sheet.png";
await sheet.decode();

// A janela é uma moldura maior que o sprite (o Windows não deixa janelas
// tão estreitas). O canvas tem a resolução real da janela e o sprite é
// desenhado centralizado, com os pés na base, no tamanho `scale` do pet.json
// (o mesmo que o motor em Rust usa).
let last: FramePayload | undefined;
function fitCanvas() {
  canvas.width = Math.round(canvas.clientWidth * devicePixelRatio);
  canvas.height = Math.round(canvas.clientHeight * devicePixelRatio);
  if (last) draw(last);
}

function draw(p: FramePayload) {
  last = p;
  const { frameWidth: fw, frameHeight: fh } = cfg;
  const { width: W, height: H } = canvas;
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.clearRect(0, 0, W, H);
  if (!p.visible) return;
  const k = (cfg.scale ?? 2) * devicePixelRatio;
  const sw = fw * k;
  const sh = fh * k;
  // Deforma a partir dos pés (centro da base), conservando +/- o volume.
  const s = p.squash / 100;
  const sy = 1 - s;
  const sx = 1 + s * 0.7;
  ctx.translate(Math.round(W / 2), H);
  ctx.scale(sx * (p.flip ? -1 : 1), sy);
  ctx.imageSmoothingEnabled = false;
  ctx.drawImage(sheet, p.frame * fw, 0, fw, fh, -sw / 2, -sh, sw, sh);
}

fitCanvas();
window.addEventListener("resize", fitCanvas);
await listen<FramePayload>("pet-frame", (e) => draw(e.payload));
