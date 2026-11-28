export interface Task {
  id: number;
  title: string;
  done: boolean;
  createdAt: number;
}

export interface Settings {
  reminderMinutes: number;
  bubbleSeconds: number;
  remindersPaused: boolean;
  petHidden: boolean;
}

export interface Data {
  tasks: Task[];
  nextId: number;
  settings: Settings;
}

/** Desliga o menu de contexto padrão do WebView (Voltar/Atualizar/Inspecionar). */
export function disableContextMenu(allowInInputs = false) {
  document.addEventListener("contextmenu", (e) => {
    const t = e.target as HTMLElement;
    if (allowInInputs && (t.tagName === "INPUT" || t.isContentEditable)) return;
    e.preventDefault();
  });
}
