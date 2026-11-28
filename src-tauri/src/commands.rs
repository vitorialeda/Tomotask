//! Comandos chamados pelo widget de tarefas.

use crate::store::{now_ms, AppState, Data, Task};
use tauri::{AppHandle, Emitter, State};

type Res<T> = Result<T, String>;

/// Aplica uma mudança, grava e avisa todas as janelas.
fn mutate(app: &AppHandle, state: &State<AppState>, f: impl FnOnce(&mut Data)) -> Res<Data> {
    let snapshot = {
        let mut data = state.data.lock().map_err(|e| e.to_string())?;
        f(&mut data);
        data.clone()
    };
    state.save();
    let _ = app.emit("data-changed", &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub fn get_data(state: State<AppState>) -> Res<Data> {
    Ok(state.data.lock().map_err(|e| e.to_string())?.clone())
}

#[tauri::command]
pub fn add_task(app: AppHandle, state: State<AppState>, title: String) -> Res<Data> {
    let title = title.trim().to_string();
    if title.is_empty() {
        return Err("título vazio".into());
    }
    mutate(&app, &state, |d| {
        d.next_id += 1;
        let task = Task { id: d.next_id, title, done: false, created_at: now_ms() };
        // Nova tarefa entra logo depois da última pendente (antes das feitas).
        let pos = d.tasks.iter().rposition(|t| !t.done).map(|i| i + 1).unwrap_or(0);
        d.tasks.insert(pos, task);
    })
}

#[tauri::command]
pub fn set_done(app: AppHandle, state: State<AppState>, id: u64, done: bool) -> Res<Data> {
    mutate(&app, &state, |d| {
        if let Some(i) = d.tasks.iter().position(|t| t.id == id) {
            let mut task = d.tasks.remove(i);
            task.done = done;
            if done {
                // Feita vai para o topo das concluídas.
                let pos = d.tasks.iter().position(|t| t.done).unwrap_or(d.tasks.len());
                d.tasks.insert(pos, task);
            } else {
                // Desmarcada volta para o fim das pendentes.
                let pos = d.tasks.iter().rposition(|t| !t.done).map(|i| i + 1).unwrap_or(0);
                d.tasks.insert(pos, task);
            }
        }
    })
}

#[tauri::command]
pub fn rename_task(app: AppHandle, state: State<AppState>, id: u64, title: String) -> Res<Data> {
    let title = title.trim().to_string();
    if title.is_empty() {
        return Err("título vazio".into());
    }
    mutate(&app, &state, |d| {
        if let Some(t) = d.tasks.iter_mut().find(|t| t.id == id) {
            t.title = title;
        }
    })
}

#[tauri::command]
pub fn delete_task(app: AppHandle, state: State<AppState>, id: u64) -> Res<Data> {
    mutate(&app, &state, |d| d.tasks.retain(|t| t.id != id))
}

#[tauri::command]
pub fn clear_done(app: AppHandle, state: State<AppState>) -> Res<Data> {
    mutate(&app, &state, |d| d.tasks.retain(|t| !t.done))
}

/// Recebe a nova ordem das tarefas pendentes (ids). As feitas ficam no fim.
#[tauri::command]
pub fn reorder_tasks(app: AppHandle, state: State<AppState>, ids: Vec<u64>) -> Res<Data> {
    mutate(&app, &state, |d| {
        let mut pending: Vec<Task> = Vec::new();
        for id in &ids {
            if let Some(t) = d.tasks.iter().find(|t| t.id == *id && !t.done) {
                pending.push(t.clone());
            }
        }
        // Pendentes que não vieram na lista (não deveria acontecer) vão pro fim.
        for t in d.tasks.iter().filter(|t| !t.done && !ids.contains(&t.id)) {
            pending.push(t.clone());
        }
        let done: Vec<Task> = d.tasks.iter().filter(|t| t.done).cloned().collect();
        d.tasks = pending.into_iter().chain(done).collect();
    })
}

#[tauri::command]
pub fn set_reminder_minutes(app: AppHandle, state: State<AppState>, minutes: u32) -> Res<Data> {
    mutate(&app, &state, |d| d.settings.reminder_minutes = minutes.clamp(1, 240))
}

/// Log das páginas no terminal do `tauri dev` (ignorado no build final).
#[tauri::command]
pub fn ui_log(msg: String) {
    #[cfg(debug_assertions)]
    eprintln!("[ui] {msg}");
    #[cfg(not(debug_assertions))]
    let _ = msg;
}
