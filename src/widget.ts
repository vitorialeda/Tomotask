// Widget de tarefas preso na área de trabalho.
// A ordem da lista é a prioridade: a primeira pendente é a que o pet lembra.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { disableContextMenu, type Data, type Task } from "./types";

disableContextMenu(true);

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const pendingList = $<HTMLUListElement>("pending");
const doneList = $<HTMLUListElement>("done");
const doneSection = $<HTMLDetailsElement>("done-section");
const addForm = $<HTMLFormElement>("add-form");
const addInput = $<HTMLInputElement>("add-input");
const intervalSel = $<HTMLSelectElement>("interval");

let data: Data | null = null;
let editingId: number | null = null;

async function call(cmd: string, args: Record<string, unknown> = {}) {
  try {
    data = await invoke<Data>(cmd, args);
    render();
  } catch (err) {
    console.error(cmd, err);
  }
}

// ---------------------------------------------------------------- render

function render() {
  if (!data || editingId !== null) return;
  const pending = data.tasks.filter((t) => !t.done);
  const done = data.tasks.filter((t) => t.done);

  pendingList.replaceChildren(...pending.map((t, i) => itemEl(t, i === 0)));
  doneList.replaceChildren(...done.map((t) => itemEl(t, false)));

  $("count").textContent = pending.length ? `${pending.length} pendente${pending.length > 1 ? "s" : ""}` : "";
  $("empty").hidden = pending.length > 0;
  doneSection.hidden = done.length === 0;
  $("done-count").textContent = `(${done.length})`;

  const minutes = String(data.settings.reminderMinutes);
  if (![...intervalSel.options].some((o) => o.value === minutes)) {
    intervalSel.add(new Option(`${minutes} min`, minutes));
  }
  intervalSel.value = minutes;

  const status = data.settings.petHidden ? "pet escondido" : data.settings.remindersPaused ? "pausado" : "";
  $("status").textContent = status;
}

function itemEl(task: Task, isTop: boolean): HTMLLIElement {
  const li = document.createElement("li");
  li.className = "item" + (task.done ? " done" : "") + (isTop ? " top" : "");
  li.dataset.id = String(task.id);

  if (!task.done) {
    const handle = document.createElement("span");
    handle.className = "handle";
    handle.title = "Arraste para reordenar";
    handle.addEventListener("mousedown", () => (li.draggable = true));
    li.append(handle);
    wireDrag(li);
  }

  const check = document.createElement("button");
  check.className = "check";
  check.type = "button";
  check.title = task.done ? "Desmarcar" : "Marcar como feita";
  check.setAttribute("aria-label", check.title);
  check.addEventListener("click", () => call("set_done", { id: task.id, done: !task.done }));

  const body = document.createElement("div");
  body.className = "body";
  const title = document.createElement("div");
  title.className = "title";
  title.textContent = task.title;
  title.title = "Clique duas vezes para editar";
  title.addEventListener("dblclick", () => startEdit(title, task));
  body.append(title);
  if (isTop) {
    const hint = document.createElement("div");
    hint.className = "hint";
    const paw = document.createElement("span");
    paw.className = "icon paw";
    hint.append(paw, "próximo lembrete");
    body.append(hint);
  }

  const del = document.createElement("button");
  del.className = "delete";
  del.type = "button";
  del.title = "Excluir";
  del.setAttribute("aria-label", "Excluir");
  del.addEventListener("click", () => call("delete_task", { id: task.id }));

  li.append(check, body, del);
  return li;
}

// ---------------------------------------------------------------- edição

function startEdit(el: HTMLElement, task: Task) {
  editingId = task.id;
  el.contentEditable = "true";
  el.focus();
  document.getSelection()?.selectAllChildren(el);

  const finish = (save: boolean) => {
    el.removeEventListener("keydown", onKey);
    el.removeEventListener("blur", onBlur);
    el.contentEditable = "false";
    editingId = null;
    const title = (el.textContent ?? "").trim();
    if (save && title && title !== task.title) {
      call("rename_task", { id: task.id, title });
    } else {
      el.textContent = task.title;
      render();
    }
  };
  const onKey = (e: KeyboardEvent) => {
    if (e.key === "Enter") {
      e.preventDefault();
      finish(true);
    } else if (e.key === "Escape") {
      finish(false);
    }
  };
  const onBlur = () => finish(true);
  el.addEventListener("keydown", onKey);
  el.addEventListener("blur", onBlur);
}

// ---------------------------------------------------------------- reordenar

let dragId: number | null = null;

function clearDropMarks() {
  pendingList.querySelectorAll(".drop-before, .drop-after").forEach((n) => n.classList.remove("drop-before", "drop-after"));
}

function wireDrag(li: HTMLLIElement) {
  li.addEventListener("dragstart", (e) => {
    dragId = Number(li.dataset.id);
    li.classList.add("dragging");
    e.dataTransfer?.setData("text/plain", li.dataset.id!);
    if (e.dataTransfer) e.dataTransfer.effectAllowed = "move";
  });
  li.addEventListener("dragend", () => {
    li.draggable = false;
    li.classList.remove("dragging");
    clearDropMarks();
    dragId = null;
  });
  li.addEventListener("dragover", (e) => {
    if (dragId === null) return;
    e.preventDefault();
    const r = li.getBoundingClientRect();
    const after = e.clientY > r.top + r.height / 2;
    clearDropMarks();
    li.classList.add(after ? "drop-after" : "drop-before");
  });
  li.addEventListener("drop", (e) => {
    e.preventDefault();
    if (dragId === null || !data) return;
    const targetId = Number(li.dataset.id);
    const after = li.classList.contains("drop-after");
    clearDropMarks();
    if (targetId === dragId) return;
    const ids = data.tasks.filter((t) => !t.done).map((t) => t.id).filter((id) => id !== dragId);
    const idx = ids.indexOf(targetId) + (after ? 1 : 0);
    ids.splice(idx, 0, dragId);
    call("reorder_tasks", { ids });
  });
}

// ---------------------------------------------------------------- eventos

addForm.addEventListener("submit", (e) => {
  e.preventDefault();
  const title = addInput.value.trim();
  if (!title) return;
  addInput.value = "";
  call("add_task", { title });
});

intervalSel.addEventListener("change", () => call("set_reminder_minutes", { minutes: Number(intervalSel.value) }));
$("clear-done").addEventListener("click", () => call("clear_done"));
$("grip").addEventListener("mousedown", (e) => {
  e.preventDefault();
  getCurrentWindow().startResizeDragging("SouthEast");
});

// Avatar do pet no cabeçalho (primeiro frame do spritesheet).
const avatar = $<HTMLCanvasElement>("avatar");
const sheet = new Image();
sheet.src = "/pet/sheet.png";
sheet.onload = () => avatar.getContext("2d")!.drawImage(sheet, 0, 0, 32, 32, 0, 0, 32, 32);

await listen<Data>("data-changed", (e) => {
  data = e.payload;
  render();
});
await call("get_data");
