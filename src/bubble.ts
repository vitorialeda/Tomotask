// Balão de fala do pet. Não tem botões: a janela inteira ignora o mouse.
// O texto aparece letra por letra; o resto já ocupa espaço (invisível), então
// o balão não muda de tamanho enquanto "digita".
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { disableContextMenu } from "./types";

interface BubblePayload {
  visible: boolean;
  /** "emote" = só um "!" (percebeu algo); "speech" = fala normal */
  kind: "emote" | "speech";
  /** muda a cada fala nova */
  seq: number;
  text: string;
  task: string | null;
  /** x do pet, em px CSS, relativo à esquerda da janela do balão */
  tail: number;
  /** ms por caractere na digitação */
  typeMs: number;
}

disableContextMenu();

const bubble = document.getElementById("bubble")!;
const textEl = document.getElementById("text")!;
const taskEl = document.getElementById("task")!;

let currentSeq = -1;
let typing: number | undefined;

/** Preenche o elemento com uma parte visível e o resto "fantasma". */
function setPartial(el: HTMLElement, full: string, shown: number) {
  if (!full) {
    el.replaceChildren(); // vazio de verdade, para o CSS :empty esconder
    return;
  }
  const chars = [...full];
  const vis = document.createElement("span");
  vis.textContent = chars.slice(0, shown).join("");
  const ghost = document.createElement("span");
  ghost.className = "ghost";
  ghost.textContent = chars.slice(shown).join("");
  el.replaceChildren(vis, ghost);
}

function typeOut(text: string, task: string, msPerChar: number) {
  window.clearInterval(typing);
  const t = [...text].length;
  const k = [...task].length;
  const start = performance.now();
  // Quantas letras mostrar vem do relógio, não de contar ticks: se o timer
  // atrasar, o texto se completa no próximo tick em vez de "travar".
  const tick = () => {
    const i = Math.floor((performance.now() - start) / msPerChar);
    setPartial(textEl, text, Math.min(i, t));
    setPartial(taskEl, task, Math.max(0, i - t));
    if (i >= t + k) window.clearInterval(typing);
  };
  tick();
  typing = window.setInterval(tick, msPerChar);
}

// Diagnóstico (só aparece no terminal do `tauri dev`).
const log = (msg: string) => invoke("ui_log", { msg: `bubble: ${msg}` }).catch(() => {});
document.addEventListener("visibilitychange", () => log(`visibility=${document.visibilityState}`));
log(`carregou, visibility=${document.visibilityState}`);

/** Tamanho de um "pixel" do desenho do balão, em px CSS (igual ao scale do pet). */
const PX = 2;
/** Meia largura da pontinha (9 pixels de largura → 4,5 pixels). */
const TAIL_HALF = 4.5 * PX;
/** A pontinha não pode invadir os cantos em degrau (2 pixels) do balão. */
const TAIL_MIN = TAIL_HALF + 2 * PX;

/** Arredonda a largura para múltiplo de PX, para as bordas caírem na grade. */
function snapWidth() {
  bubble.style.width = "";
  const w = bubble.getBoundingClientRect().width;
  bubble.style.width = `${Math.ceil(w / PX) * PX}px`;
}

function placeTail(tail: number) {
  const x = Math.min(Math.max(tail - bubble.offsetLeft, TAIL_MIN), bubble.offsetWidth - TAIL_MIN);
  // Borda esquerda da pontinha em múltiplo de PX, alinhada com o balão.
  const left = Math.round((x - TAIL_HALF) / PX) * PX;
  bubble.style.setProperty("--tail", `${left + TAIL_HALF}px`);
}

// Garante a fonte pixel carregada antes da primeira fala, senão snapWidth()
// mede o texto com a fonte reserva e o balão fica com a largura errada.
await Promise.all(
  ['16px "Pixelify Sans"', '600 16px "Pixelify Sans"', '700 32px "Pixelify Sans"'].map((f) =>
    document.fonts.load(f),
  ),
).catch(() => log("fonte pixel não carregou"));

await listen<BubblePayload>("bubble", ({ payload }) => {
  if (payload.visible && payload.seq !== currentSeq) {
    currentSeq = payload.seq;
    const emote = payload.kind === "emote";
    bubble.classList.toggle("emote", emote);
    if (emote) {
      window.clearInterval(typing);
      textEl.textContent = payload.text;
      taskEl.textContent = "";
    } else {
      typeOut(payload.text, payload.task ?? "", payload.typeMs);
      log(`fala #${payload.seq}, visibility=${document.visibilityState}`);
    }
    snapWidth();
  }
  if (payload.visible) placeTail(payload.tail);
  bubble.classList.toggle("hidden", !payload.visible);
});
