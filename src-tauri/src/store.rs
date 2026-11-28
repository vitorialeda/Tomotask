//! Persistência: tarefas + configurações em %APPDATA%/com.tomotask.app/data.json

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    pub id: u64,
    pub title: String,
    pub done: bool,
    pub created_at: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// Intervalo entre lembretes do pet.
    pub reminder_minutes: u32,
    /// Quanto tempo o balão fica na tela.
    pub bubble_seconds: u32,
    pub reminders_paused: bool,
    pub pet_hidden: bool,
    /// Posição/tamanho do widget em pixels físicos.
    pub widget_x: Option<i32>,
    pub widget_y: Option<i32>,
    pub widget_w: Option<u32>,
    pub widget_h: Option<u32>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            reminder_minutes: 20,
            bubble_seconds: 8,
            reminders_paused: false,
            pet_hidden: false,
            widget_x: None,
            widget_y: None,
            widget_w: None,
            widget_h: None,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Data {
    /// Ordem da lista = prioridade. A primeira pendente é a que o pet lembra.
    pub tasks: Vec<Task>,
    pub next_id: u64,
    pub settings: Settings,
}

impl Data {
    pub fn top_task(&self) -> Option<&Task> {
        self.tasks.iter().find(|t| !t.done)
    }
}

pub struct AppState {
    pub data: Mutex<Data>,
    path: PathBuf,
    /// Mudanças de baixa prioridade (posição do widget) gravadas pelo loop.
    pub dirty: AtomicBool,
    /// Pedido de lembrete imediato (menu da bandeja).
    pub remind_now: AtomicBool,
}

impl AppState {
    pub fn load(dir: PathBuf) -> Self {
        let _ = fs::create_dir_all(&dir);
        let path = dir.join("data.json");
        migrate_old_name(&dir, &path);
        let data = match fs::read_to_string(&path) {
            Ok(s) => match serde_json::from_str::<Data>(s.trim_start_matches('\u{feff}')) {
                Ok(d) => d,
                Err(e) => {
                    // Não sobrescreve um arquivo que não conseguimos ler.
                    eprintln!("data.json inválido ({e}); backup em data.json.bak");
                    let _ = fs::copy(&path, path.with_extension("json.bak"));
                    Data::default()
                }
            },
            Err(_) => Data::default(),
        };
        Self {
            data: Mutex::new(data),
            path,
            dirty: AtomicBool::new(false),
            remind_now: AtomicBool::new(false),
        }
    }

    /// Grava de forma atômica (arquivo temporário + rename).
    pub fn save(&self) {
        let json = {
            let data = self.data.lock().unwrap();
            serde_json::to_string_pretty(&*data)
        };
        if let Ok(json) = json {
            let tmp = self.path.with_extension("json.tmp");
            if fs::write(&tmp, json).is_ok() {
                let _ = fs::rename(&tmp, &self.path);
            }
        }
        self.dirty.store(false, Ordering::Relaxed);
    }

    pub fn save_if_dirty(&self) {
        if self.dirty.load(Ordering::Relaxed) {
            self.save();
        }
    }
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// O app se chamava PettyTask e guardava os dados em `com.pettytask.app`.
/// Na primeira execução como Tomotask, copia de lá (a pasta antiga fica
/// intacta, como backup).
fn migrate_old_name(dir: &std::path::Path, path: &std::path::Path) {
    if path.exists() {
        return;
    }
    if let Some(old) = dir.parent().map(|p| p.join("com.pettytask.app").join("data.json")) {
        if old.exists() {
            let _ = fs::copy(&old, path);
        }
    }
}
