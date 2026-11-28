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

function placeTail(tail: number) {
  const x = Math.min(Math.max(tail - bubble.offsetLeft, 14), bubble.offsetWidth - 14);
  bubble.style.setProperty("--tail", `${x}px`);
}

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
  }
  if (payload.visible) placeTail(payload.tail);
  bubble.classList.toggle("hidden", !payload.visible);
});
