//! Motor do pet: loop fixo de 25 ticks/s (40 ms, como o shimeji-ee), máquina
//! de estados, física de queda/arremesso e os lembretes.
//!
//! Inspirado na separação do shimeji-ee:
//! - *Action*: sequência de poses (frame do spritesheet + duração em ticks +
//!   velocidade para frente).
//! - *Behavior*: escolha de longo prazo, sorteada por peso, que roda uma action
//!   por N ticks.
//!
//! Lembretes "orgânicos":
//! - o intervalo é uma média (±25%), não um relógio fixo;
//! - na hora de lembrar, o pet espera uma pausa sua (parou de digitar/mexer);
//! - ele reage ao que acontece: você voltou, concluiu a tarefa do topo ou
//!   mudou a prioridade;
//! - antes de falar ele percebe ("!"), vem correndo até perto do cursor e dá
//!   um pulinho; as frases ficam mais insistentes se a tarefa continua parada.
//!
//! Tudo que é arte/texto vem de `public/pet/pet.json`.
//!
//! Coordenadas em pixels físicos. `x` = centro do pet, `y` = base (pés).
//! A arte é desenhada olhando para a esquerda; `facing_right` espelha.

use crate::store::{AppState, Data};
use crate::win;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::Ordering;
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, WebviewWindow};

const TICK: Duration = Duration::from_millis(40);
const TICKS_PER_SEC: u32 = 25;
const PET_CONFIG: &str = include_str!("../../public/pet/pet.json");
/// Depois de quanto tempo sem input o pet vai dormir.
const SLEEP_AFTER_IDLE_MS: u32 = 3 * 60 * 1000;
/// Primeiro lembrete depois que o app abre.
const FIRST_REMINDER: Duration = Duration::from_secs(60);
/// "Pausa" do usuário: tempo sem input que conta como um bom momento para falar.
const PAUSE_MS: u32 = 1500;
/// Se o usuário não pausar nunca, fala mesmo assim depois disso.
const MAX_WAIT_FOR_PAUSE: Duration = Duration::from_secs(120);
/// Só dá "oi, voltou" se não falou nada nos últimos minutos.
const WELCOME_MIN_GAP: Duration = Duration::from_secs(120);
/// Tempo máximo correndo até o cursor antes de falar.
const APPROACH_TICKS: u32 = 4 * TICKS_PER_SEC;
/// Velocidade da digitação do balão (precisa bater com bubble.ts).
const TYPE_MS_PER_CHAR: u32 = 28;

// ---------------------------------------------------------------- config

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Pose {
    frame: u32,
    ticks: u32,
    /// Pixels do sprite por tick, na direção em que o pet está olhando.
    #[serde(default)]
    speed: f64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BehaviorCfg {
    action: String,
    weight: u32,
    min_ticks: u32,
    max_ticks: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Physics {
    /// Pixels do sprite por tick².
    gravity: f64,
    air_resistance: f64,
    /// Quanto da velocidade sobra ao bater na borda da tela.
    bounce: f64,
    /// Velocidade inicial do pulinho antes de falar (px do sprite por tick).
    hop: f64,
    /// Quanto da velocidade vertical sobra ao quicar no chão.
    #[serde(default = "d_floor_bounce")]
    floor_bounce: f64,
    /// Abaixo desta velocidade de impacto (px do sprite por tick) não quica, só assenta.
    #[serde(default = "d_bounce_min_speed")]
    bounce_min_speed: f64,
    /// Quanto da velocidade horizontal sobra por tick deslizando no chão.
    #[serde(default = "d_ground_friction")]
    ground_friction: f64,
    /// Amassada máxima no impacto (0.3 = 30% mais baixo).
    #[serde(default = "d_squash")]
    squash: f64,
}

fn d_scale() -> f64 { 2.0 }
fn d_floor_bounce() -> f64 { 0.35 }
fn d_bounce_min_speed() -> f64 { 3.0 }
fn d_ground_friction() -> f64 { 0.8 }
fn d_squash() -> f64 { 0.3 }

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RemindPhrases {
    gentle: Vec<String>,
    normal: Vec<String>,
    insistent: Vec<String>,
}

/// Frases por situação. A tarefa aparece logo abaixo, em destaque.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SpeechCfg {
    remind: RemindPhrases,
    welcome_back: Vec<String>,
    new_top: Vec<String>,
    done: Vec<String>,
    all_done: Vec<String>,
    empty: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PetConfig {
    frame_width: u32,
    frame_height: u32,
    /// px de tela (lógicos) por px do sprite.
    #[serde(default = "d_scale")]
    scale: f64,
    actions: HashMap<String, Vec<Pose>>,
    behaviors: Vec<BehaviorCfg>,
    physics: Physics,
    speech: SpeechCfg,
}

// ---------------------------------------------------------------- eventos

#[derive(Serialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
struct FramePayload {
    frame: u32,
    flip: bool,
    visible: bool,
    /// Amassado/esticado em centésimos: >0 achata e alarga, <0 estica para cima.
    squash: i32,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct BubblePayload {
    visible: bool,
    /// "emote" (só um "!") ou "speech".
    kind: &'static str,
    /// Muda a cada nova fala; o balão só reinicia a digitação quando muda.
    seq: u64,
    text: String,
    task: Option<String>,
    /// Posição horizontal da "pontinha" do balão, em px CSS.
    tail: f64,
    type_ms: u32,
}

// ---------------------------------------------------------------- engine

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    /// Rodando behaviors sorteados (andar, parar, sentar...).
    Idle,
    /// Correndo até perto do cursor para dar um recado.
    Approaching { target_x: f64, ticks_left: u32 },
    Talking,
    Sleeping,
    Dragged,
    Falling { vx: f64, vy: f64 },
}

/// Motivo de uma fala, em ordem crescente de prioridade.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Reason {
    /// O intervalo passou.
    Timer,
    /// A tarefa do topo mudou (nova primeira tarefa ou reordenação).
    NewTop,
    /// O usuário voltou depois de ficar um tempo fora.
    WelcomeBack,
    /// A tarefa do topo foi concluída.
    Done,
    /// "Lembrar agora" na bandeja.
    Manual,
}

impl Reason {
    /// Vem correndo até o cursor antes de falar? (Reações são no lugar.)
    fn approaches(self) -> bool {
        matches!(self, Reason::Timer | Reason::WelcomeBack | Reason::Manual)
    }
}

#[derive(Clone, Copy)]
struct Queued {
    reason: Reason,
    not_before: Instant,
    created: Instant,
}

struct Engine {
    app: AppHandle,
    cfg: PetConfig,
    pet: WebviewWindow,
    bubble: WebviewWindow,
    pet_hwnd: isize,
    bubble_hwnd: isize,
    /// O loop também vigia se o widget continua no fundo.
    widget_hwnd: Option<isize>,

    // tamanhos em px físicos
    /// tamanho do sprite na tela (é o que conta para colisão e clique)
    w: f64,
    h: f64,
    /// tamanho da janela do pet (sprite centralizado, pés na base)
    win_w: f64,
    win_h: f64,
    /// px físicos por px do sprite
    px: f64,
    bw: f64,
    bh: f64,
    bubble_scale: f64,
    area: win::Rect,

    x: f64,
    y: f64,
    facing_right: bool,
    mode: Mode,
    action: String,
    pose_idx: usize,
    pose_left: u32,
    behavior_left: u32,

    /// Mola do "squash & stretch" (0 = forma normal).
    squash: f64,
    squash_v: f64,

    btn_prev: bool,
    grab: (f64, f64),
    trail: VecDeque<(f64, f64)>,

    visible: bool,

    // fala
    queued: Option<Queued>,
    /// Recado em andamento (correndo/pulando antes de falar).
    delivering: Option<Reason>,
    next_reminder: Instant,
    last_spoke: Instant,
    last_phrase: String,
    /// Quantas vezes cada tarefa já foi lembrada (para subir o tom).
    reminded: HashMap<u64, u32>,
    /// Tarefa do topo na última checagem (para perceber mudanças).
    last_top: Option<u64>,
    /// Ticks restantes "mexendo a boca" (enquanto o texto é digitado).
    talk_ticks: u32,

    // balão
    bubble_left: u32,
    bubble_kind: &'static str,
    bubble_seq: u64,
    bubble_text: String,
    bubble_task: Option<String>,
    bubble_tail: f64,

    sent_frame: Option<FramePayload>,
    sent_pos: Option<(i32, i32)>,
    sent_bubble_pos: Option<(i32, i32)>,

    tick: u64,
    rng: u64,
}

pub fn spawn(app: AppHandle) -> tauri::Result<()> {
    let cfg: PetConfig = serde_json::from_str(PET_CONFIG).expect("pet.json inválido");
    let pet = app.get_webview_window("pet").expect("janela pet");
    let bubble = app.get_webview_window("bubble").expect("janela bubble");
    let pet_hwnd = pet.hwnd()?.0 as isize;
    let bubble_hwnd = bubble.hwnd()?.0 as isize;
    let widget_hwnd = app.get_webview_window("widget").and_then(|w| w.hwnd().ok()).map(|h| h.0 as isize);
    win::ensure_overlay_style(pet_hwnd, true);
    win::ensure_overlay_style(bubble_hwnd, true);
    let last_top = app.state::<AppState>().data.lock().ok().and_then(|d| d.top_task().map(|t| t.id));

    let now = Instant::now();
    let area = win::work_area();
    let mut e = Engine {
        app,
        cfg,
        pet,
        bubble,
        pet_hwnd,
        bubble_hwnd,
        widget_hwnd,
        w: 64.0,
        h: 64.0,
        win_w: 160.0,
        win_h: 80.0,
        px: 2.0,
        bw: 240.0,
        bh: 110.0,
        bubble_scale: 1.0,
        area,
        x: 0.0,
        y: 0.0,
        facing_right: false,
        mode: Mode::Falling { vx: 0.0, vy: 0.0 },
        action: String::new(),
        pose_idx: 0,
        pose_left: 1,
        behavior_left: 0,
        squash: 0.0,
        squash_v: 0.0,
        btn_prev: false,
        grab: (0.0, 0.0),
        trail: VecDeque::with_capacity(5),
        visible: true,
        queued: None,
        delivering: None,
        next_reminder: now + FIRST_REMINDER,
        last_spoke: now,
        last_phrase: String::new(),
        reminded: HashMap::new(),
        last_top,
        talk_ticks: 0,
        bubble_left: 0,
        bubble_kind: "speech",
        bubble_seq: 0,
        bubble_text: String::new(),
        bubble_task: None,
        bubble_tail: 0.0,
        sent_frame: None,
        sent_pos: None,
        sent_bubble_pos: None,
        tick: 0,
        rng: crate::store::now_ms() | 1,
    };
    e.refresh_sizes();
    // Entrada: cai do topo da tela numa posição aleatória.
    let span = (e.area.right - e.area.left - e.w).max(1.0);
    e.x = e.area.left + e.w / 2.0 + e.rand_f64() * span;
    e.y = e.area.top + e.h;
    e.set_action("fall");

    thread::Builder::new().name("pet-loop".into()).spawn(move || {
        let mut next = Instant::now();
        loop {
            e.step();
            next += TICK;
            let now = Instant::now();
            if next > now {
                thread::sleep(next - now);
            } else if now - next > TICK * 5 {
                // Ficou muito atrasado (PC suspenso etc.): não tenta compensar.
                next = now;
            }
        }
    })?;
    Ok(())
}

impl Engine {
    // ------------------------------------------------------------ util

    fn rand_u32(&mut self) -> u32 {
        // xorshift64
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng = x;
        (x >> 32) as u32
    }

    fn rand_f64(&mut self) -> f64 {
        self.rand_u32() as f64 / u32::MAX as f64
    }

    fn rand_range(&mut self, min: u32, max: u32) -> u32 {
        if max <= min {
            return min;
        }
        min + self.rand_u32() % (max - min + 1)
    }

    /// Intervalo até o próximo lembrete: a média configurada ±25%.
    fn jittered_interval(&mut self, minutes: u32) -> Duration {
        let base = minutes.max(1) as f64 * 60.0;
        Duration::from_secs_f64(base * (0.75 + 0.5 * self.rand_f64()))
    }

    fn floor(&self) -> f64 {
        self.area.bottom
    }

    fn refresh_sizes(&mut self) {
        // O sprite tem tamanho próprio; a janela é só uma moldura maior em
        // volta dele (o Windows impõe largura mínima a janelas, ~136 px).
        if let Ok(f) = self.pet.scale_factor() {
            self.px = self.cfg.scale * f;
            self.w = self.cfg.frame_width as f64 * self.px;
            self.h = self.cfg.frame_height as f64 * self.px;
        }
        if let Ok(s) = self.pet.outer_size() {
            if s.width > 0 {
                self.win_w = s.width as f64;
                self.win_h = s.height as f64;
            }
        }
        if let Ok(s) = self.bubble.outer_size() {
            self.bw = s.width as f64;
            self.bh = s.height as f64;
        }
        if let Ok(f) = self.bubble.scale_factor() {
            self.bubble_scale = f;
        }
    }

    // ------------------------------------------------------------ animação

    fn set_action(&mut self, name: &str) {
        if self.action == name {
            return;
        }
        if let Some(poses) = self.cfg.actions.get(name) {
            self.action = name.to_string();
            self.pose_idx = 0;
            self.pose_left = poses.first().map(|p| p.ticks.max(1)).unwrap_or(1);
        }
    }

    /// Avança a animação um tick; devolve a velocidade da pose atual (px físicos).
    fn animate(&mut self) -> f64 {
        let Some(poses) = self.cfg.actions.get(&self.action) else { return 0.0 };
        if poses.is_empty() {
            return 0.0;
        }
        let speed = poses[self.pose_idx].speed * self.px;
        self.pose_left = self.pose_left.saturating_sub(1);
        if self.pose_left == 0 {
            self.pose_idx = (self.pose_idx + 1) % poses.len();
            self.pose_left = poses[self.pose_idx].ticks.max(1);
        }
        speed
    }

    fn current_frame(&self) -> u32 {
        self.cfg
            .actions
            .get(&self.action)
            .and_then(|p| p.get(self.pose_idx))
            .map(|p| p.frame)
            .unwrap_or(0)
    }

    fn pick_behavior(&mut self) {
        let total: u32 = self.cfg.behaviors.iter().map(|b| b.weight).sum();
        if total == 0 {
            self.set_action("stand");
            self.behavior_left = 50;
            return;
        }
        let mut roll = self.rand_u32() % total;
        let mut chosen = 0;
        for (i, b) in self.cfg.behaviors.iter().enumerate() {
            if roll < b.weight {
                chosen = i;
                break;
            }
            roll -= b.weight;
        }
        let (action, min, max) = {
            let b = &self.cfg.behaviors[chosen];
            (b.action.clone(), b.min_ticks, b.max_ticks)
        };
        // Recomeça a animação mesmo se for a mesma action.
        self.action.clear();
        self.set_action(&action);
        self.behavior_left = self.rand_range(min, max);
        let moves = self
            .cfg
            .actions
            .get(&action)
            .map(|p| p.iter().any(|p| p.speed != 0.0))
            .unwrap_or(false);
        if moves && self.rand_u32().is_multiple_of(2) {
            self.facing_right = !self.facing_right;
        }
    }

    fn enter_idle(&mut self) {
        self.mode = Mode::Idle;
        self.pick_behavior();
    }

    // ------------------------------------------------------------ loop

    fn step(&mut self) {
        self.tick += 1;
        let app = self.app.clone();
        let state = app.state::<AppState>();

        // 1x por segundo: ambiente, visibilidade, gravação pendente.
        if self.tick % TICKS_PER_SEC as u64 == 1 {
            self.area = win::work_area();
            self.refresh_sizes();
            let hidden = state.data.lock().map(|d| d.settings.pet_hidden).unwrap_or(false);
            let visible = !hidden && !win::fullscreen_app_running();
            if visible != self.visible {
                self.visible = visible;
                if !visible {
                    self.cancel_speech();
                }
            }
            self.sent_frame = None; // reenvia o frame (caso a página tenha recarregado)
            if let Some(widget) = self.widget_hwnd {
                win::keep_at_bottom(widget);
            }
            state.save_if_dirty();
        }
        // 5x por segundo: percebe mudanças na lista e no relógio.
        if self.tick.is_multiple_of(5) {
            self.observe_tasks(&state);
            self.check_timer(&state);
        }
        if state.remind_now.swap(false, Ordering::Relaxed) {
            self.enqueue(Reason::Manual, Duration::ZERO, &state);
        }

        self.handle_mouse();

        match self.mode {
            Mode::Idle => self.step_idle(),
            Mode::Approaching { target_x, ticks_left } => self.step_approaching(target_x, ticks_left),
            Mode::Talking => self.step_talking(),
            Mode::Sleeping => self.step_sleeping(&state),
            Mode::Dragged => self.step_dragged(),
            Mode::Falling { vx, vy } => self.step_falling(vx, vy, &state),
        }

        self.try_deliver();
        self.step_bubble();
        self.step_squash();
        self.render();
    }

    fn handle_mouse(&mut self) {
        let (cx, cy) = win::cursor_pos();
        let btn = win::primary_button_down();
        let over = self.visible
            && cx >= self.x - self.w / 2.0
            && cx < self.x + self.w / 2.0
            && cy >= self.y - self.h
            && cy < self.y;
        let dragging = self.mode == Mode::Dragged;

        // Só "segura" o mouse quando o cursor está em cima do pet.
        win::ensure_overlay_style(self.pet_hwnd, !(over || dragging));
        win::ensure_overlay_style(self.bubble_hwnd, true);

        if btn && !self.btn_prev && over && !dragging {
            self.mode = Mode::Dragged;
            self.grab = (self.x - cx, self.y - cy);
            self.trail.clear();
            self.set_action("dragged");
        }
        self.btn_prev = btn;
    }

    fn walk_forward(&mut self, speed: f64) {
        if speed == 0.0 {
            return;
        }
        let half = self.w / 2.0;
        let dir = if self.facing_right { 1.0 } else { -1.0 };
        self.x += speed * dir;
        if self.x < self.area.left + half {
            self.x = self.area.left + half;
            self.facing_right = true;
        } else if self.x > self.area.right - half {
            self.x = self.area.right - half;
            self.facing_right = false;
        }
    }

    /// Se o chão "sumiu" (barra de tarefas mudou), cai. Devolve true se caiu.
    fn check_ground(&mut self) -> bool {
        let floor = self.floor();
        if self.y < floor - 1.0 {
            self.mode = Mode::Falling { vx: 0.0, vy: 0.0 };
            self.set_action("fall");
            return true;
        }
        self.y = floor;
        // Mantém dentro da tela se a resolução mudou.
        let half = self.w / 2.0;
        self.x = self.x.clamp(self.area.left + half, (self.area.right - half).max(self.area.left + half));
        false
    }

    fn step_idle(&mut self) {
        if self.check_ground() {
            return;
        }
        if win::idle_ms() > SLEEP_AFTER_IDLE_MS {
            self.mode = Mode::Sleeping;
            self.set_action("sleep");
            return;
        }
        let speed = self.animate();
        self.walk_forward(speed);
        self.behavior_left = self.behavior_left.saturating_sub(1);
        if self.behavior_left == 0 {
            self.pick_behavior();
        }
    }

    fn step_sleeping(&mut self, state: &AppState) {
        if self.check_ground() {
            return;
        }
        self.animate();
        if win::idle_ms() < 1000 {
            // Acordou junto com o usuário: espreguiça e, se faz tempo que não
            // fala, dá as boas-vindas lembrando da tarefa.
            self.mode = Mode::Idle;
            self.set_action("stand");
            self.behavior_left = 60;
            if self.last_spoke.elapsed() >= WELCOME_MIN_GAP {
                let delay = Duration::from_millis(1500 + self.rand_range(0, 2000) as u64);
                self.enqueue(Reason::WelcomeBack, delay, state);
            }
        }
    }

    fn step_approaching(&mut self, target_x: f64, ticks_left: u32) {
        if self.check_ground() {
            return;
        }
        self.facing_right = target_x > self.x;
        let speed = self.animate();
        let left = ticks_left.saturating_sub(1);
        if (target_x - self.x).abs() <= speed.max(1.0) || left == 0 {
            if (target_x - self.x).abs() <= speed.max(1.0) {
                self.x = target_x;
            }
            self.hop();
        } else {
            self.walk_forward(speed);
            self.mode = Mode::Approaching { target_x, ticks_left: left };
        }
    }

    fn step_talking(&mut self) {
        if self.check_ground() {
            return;
        }
        self.animate();
        if self.talk_ticks > 0 {
            self.talk_ticks -= 1;
            if self.talk_ticks == 0 {
                // Terminou de "digitar": fecha a boca e fica olhando.
                self.set_action("stand");
            }
        }
        if self.bubble_left == 0 {
            self.enter_idle();
        }
    }

    fn step_dragged(&mut self) {
        let (cx, cy) = win::cursor_pos();
        self.x = cx + self.grab.0;
        self.y = cy + self.grab.1;
        self.trail.push_back((cx, cy));
        if self.trail.len() > 4 {
            self.trail.pop_front();
        }
        self.animate();
        if !win::primary_button_down() {
            // Soltou: arremessa com a velocidade dos últimos ticks.
            let (vx, vy) = match (self.trail.front(), self.trail.back()) {
                (Some(a), Some(b)) if self.trail.len() > 1 => {
                    let n = (self.trail.len() - 1) as f64;
                    ((b.0 - a.0) / n, (b.1 - a.1) / n)
                }
                _ => (0.0, 0.0),
            };
            let max = 30.0 * self.px;
            self.mode = Mode::Falling { vx: vx.clamp(-max, max), vy: vy.clamp(-max, max) };
            self.set_action("fall");
        }
    }

    fn step_falling(&mut self, mut vx: f64, mut vy: f64, state: &AppState) {
        let p = &self.cfg.physics;
        let (g, air, bounce) = (p.gravity * self.px, p.air_resistance, p.bounce);
        let (floor_bounce, min_speed, friction) = (p.floor_bounce, p.bounce_min_speed, p.ground_friction);
        vx -= vx * air;
        vy += g - vy * air;
        self.x += vx;
        self.y += vy;

        let half = self.w / 2.0;
        if self.x < self.area.left + half {
            self.x = self.area.left + half;
            vx = -vx * bounce;
        } else if self.x > self.area.right - half {
            self.x = self.area.right - half;
            vx = -vx * bounce;
        }
        if self.y - self.h < self.area.top {
            self.y = self.area.top + self.h;
            vy = vy.max(0.0);
        }
        if vx.abs() > 0.5 {
            self.facing_right = vx > 0.0;
        }
        self.animate();

        if self.y >= self.floor() {
            self.y = self.floor();
            let impact = vy / self.px; // px do sprite por tick
            if impact > 1.0 {
                self.impact(impact);
            }
            // Quica (menos a cada vez). No pulinho antes de falar, só assenta.
            if impact > min_speed && self.delivering.is_none() {
                self.mode = Mode::Falling { vx: vx * friction, vy: -vy * floor_bounce };
                return;
            }
            // Caiu de lado: escorrega com atrito até parar.
            if vx.abs() > 0.5 * self.px && self.delivering.is_none() {
                self.mode = Mode::Falling { vx: vx * friction, vy: 0.0 };
                return;
            }
            if self.delivering.is_some() {
                // Aterrissou do pulinho: agora fala.
                self.speak_now(state);
            } else if self.bubble_left > 0 && self.bubble_kind == "speech" {
                // Foi arrastado no meio da fala: continua falando.
                self.mode = Mode::Talking;
                self.set_action("stand");
            } else {
                self.mode = Mode::Idle;
                self.set_action("stand");
                self.behavior_left = self.rand_range(25, 50);
            }
        } else {
            self.mode = Mode::Falling { vx, vy };
        }
    }

    /// Bateu no chão: amassa proporcional à força do impacto.
    fn impact(&mut self, speed: f64) {
        let amount = (speed / 12.0).min(1.0) * self.cfg.physics.squash;
        if amount > self.squash {
            self.squash = amount;
            self.squash_v = 0.0;
        }
    }

    /// Mola amortecida: volta à forma normal passando um pouco do ponto
    /// (estica depois de amassar) e assenta em ~0,5 s.
    fn step_squash(&mut self) {
        if self.squash == 0.0 && self.squash_v == 0.0 {
            return;
        }
        self.squash_v += -0.35 * self.squash - 0.25 * self.squash_v;
        self.squash += self.squash_v;
        if self.squash.abs() < 0.005 && self.squash_v.abs() < 0.005 {
            self.squash = 0.0;
            self.squash_v = 0.0;
        }
    }

    // ------------------------------------------------------------ lembretes

    /// Percebe o que mudou na lista: tarefa do topo concluída, nova prioridade.
    fn observe_tasks(&mut self, state: &AppState) {
        let (top, prev_done, prev_exists) = match state.data.lock() {
            Ok(d) => {
                let top = d.top_task().map(|t| t.id);
                let prev = self.last_top.and_then(|id| d.tasks.iter().find(|t| t.id == id));
                (top, prev.map(|t| t.done).unwrap_or(false), prev.is_some())
            }
            Err(_) => return,
        };
        if top == self.last_top {
            return;
        }
        let prev = self.last_top;
        self.last_top = top;
        let small = Duration::from_millis(500);
        match prev {
            // A primeira da fila foi concluída: comemora e anuncia a próxima.
            Some(_) if prev_done => self.enqueue(Reason::Done, small, state),
            // Ela continua pendente, mas outra passou na frente.
            Some(_) if prev_exists && top.is_some() => {
                self.enqueue(Reason::NewTop, Duration::from_secs(2), state)
            }
            // Lista estava vazia e ganhou uma tarefa.
            None if top.is_some() => self.enqueue(Reason::NewTop, Duration::from_secs(2), state),
            // Excluiu a do topo: fica quieto.
            _ => {}
        }
    }

    fn check_timer(&mut self, state: &AppState) {
        if Instant::now() < self.next_reminder {
            return;
        }
        let minutes = state.data.lock().map(|d| d.settings.reminder_minutes).unwrap_or(20);
        // Reagenda já; quando a fala sair de verdade, conta de novo a partir dali.
        self.next_reminder = Instant::now() + self.jittered_interval(minutes);
        self.enqueue(Reason::Timer, Duration::ZERO, state);
    }

    /// Guarda um recado para o melhor momento. Um recado mais importante
    /// substitui um menos importante que ainda não saiu.
    fn enqueue(&mut self, reason: Reason, delay: Duration, state: &AppState) {
        let paused = state.data.lock().map(|d| d.settings.reminders_paused).unwrap_or(false);
        if paused && reason != Reason::Manual {
            return;
        }
        if let Some(q) = self.queued {
            if q.reason > reason {
                return;
            }
        }
        let now = Instant::now();
        self.queued = Some(Queued { reason, not_before: now + delay, created: now });
    }

    /// Entrega o recado guardado quando o momento é bom.
    fn try_deliver(&mut self) {
        let Some(q) = self.queued else { return };
        let now = Instant::now();
        if now < q.not_before {
            return;
        }
        if !self.visible {
            // Escondido/tela cheia: lembrete periódico espera; reações perdem a graça.
            if q.reason != Reason::Timer && now - q.created > Duration::from_secs(60) {
                self.queued = None;
            }
            return;
        }
        let free = match self.mode {
            Mode::Idle => true,
            Mode::Sleeping => q.reason == Reason::Manual,
            Mode::Talking => q.reason >= Reason::Done && self.delivering.is_none(),
            _ => false,
        };
        if !free {
            return;
        }
        // Lembrete periódico espera você dar uma pausa (parar de digitar/mexer).
        if q.reason == Reason::Timer && win::idle_ms() < PAUSE_MS && now - q.created < MAX_WAIT_FOR_PAUSE {
            return;
        }
        self.queued = None;
        self.start_delivery(q.reason);
    }

    /// Começa o "ritual": percebe, vem até o cursor e pula; ou só pula (reações).
    fn start_delivery(&mut self, reason: Reason) {
        #[cfg(debug_assertions)]
        eprintln!("[pet] recado: {reason:?}");
        self.delivering = Some(reason);
        if reason.approaches() {
            self.show_emote();
            let (cx, _) = win::cursor_pos();
            let half = self.w / 2.0;
            // Para um pouco antes do cursor, do lado em que já está.
            let side = if cx > self.x { -1.0 } else { 1.0 };
            let target = (cx + side * self.w * 0.9)
                .clamp(self.area.left + half, (self.area.right - half).max(self.area.left + half));
            if (target - self.x).abs() > self.w * 0.5 {
                self.facing_right = target > self.x;
                self.action.clear();
                self.set_action("run");
                self.mode = Mode::Approaching { target_x: target, ticks_left: APPROACH_TICKS };
                return;
            }
        }
        self.hop();
    }

    fn hop(&mut self) {
        // Estica um pouquinho ao pegar impulso.
        self.squash = -0.12;
        self.squash_v = 0.0;
        let vy = -self.cfg.physics.hop * self.px;
        self.mode = Mode::Falling { vx: 0.0, vy };
        self.action.clear();
        self.set_action("jump");
    }

    /// Escolhe o texto agora (a lista pode ter mudado desde que o recado foi guardado).
    fn speak_now(&mut self, state: &AppState) {
        let Some(reason) = self.delivering.take() else { return };
        let (top, minutes) = match state.data.lock() {
            Ok(d) => (top_of(&d), d.settings.reminder_minutes),
            Err(_) => (None, 20),
        };

        let (pool, task) = match (reason, &top) {
            (Reason::Done, Some(t)) => (Pool::Done, Some(t.clone())),
            (Reason::Done, None) => (Pool::AllDone, None),
            (Reason::Manual, None) => (Pool::Empty, None),
            (_, None) => {
                // Nada para lembrar (lista esvaziou no caminho).
                self.hide_bubble();
                self.enter_idle();
                return;
            }
            (Reason::WelcomeBack, Some(t)) => (Pool::WelcomeBack, Some(t.clone())),
            (Reason::NewTop, Some(t)) => (Pool::NewTop, Some(t.clone())),
            (Reason::Timer | Reason::Manual, Some(t)) => {
                let count = self.reminded.get(&t.0).copied().unwrap_or(0);
                (Pool::Remind(count), Some(t.clone()))
            }
        };

        if let Some((id, _)) = &task {
            if matches!(reason, Reason::Timer | Reason::Manual | Reason::WelcomeBack) {
                *self.reminded.entry(*id).or_insert(0) += 1;
            }
            // Qualquer fala sobre a tarefa do topo conta como lembrete.
            self.next_reminder = Instant::now() + self.jittered_interval(minutes);
        }
        let text = self.pick_phrase(pool);
        self.say(text, task.map(|(_, title)| title));
    }

    fn pick_phrase(&mut self, pool: Pool) -> String {
        let (r1, r2) = (self.rand_u32() as usize, self.rand_u32() as usize);
        let s = &self.cfg.speech;
        let list: &Vec<String> = match pool {
            Pool::Remind(0) => &s.remind.gentle,
            Pool::Remind(1..=2) => &s.remind.normal,
            Pool::Remind(_) => &s.remind.insistent,
            Pool::WelcomeBack => &s.welcome_back,
            Pool::NewTop => &s.new_top,
            Pool::Done => &s.done,
            Pool::AllDone => &s.all_done,
            Pool::Empty => &s.empty,
        };
        if list.is_empty() {
            return String::new();
        }
        let n = list.len();
        let mut i = r1 % n;
        // Não repete a mesma frase duas vezes seguidas.
        if n > 1 && list[i] == self.last_phrase {
            i = (i + 1 + r2 % (n - 1)) % n;
        }
        let phrase = list[i].clone();
        self.last_phrase = phrase.clone();
        phrase
    }

    fn say(&mut self, text: String, task: Option<String>) {
        #[cfg(debug_assertions)]
        eprintln!("[pet] fala: {text} {}", task.as_deref().unwrap_or(""));
        let chars = (text.chars().count() + task.as_deref().map(|t| t.chars().count()).unwrap_or(0)) as u32;
        let typing_ms = chars * TYPE_MS_PER_CHAR;
        // Tempo na tela proporcional ao tamanho do texto.
        let read_secs = (3.0 + chars as f64 * 0.08).clamp(4.5, 12.0);

        self.mode = Mode::Talking;
        self.action.clear();
        self.set_action("talk");
        self.talk_ticks = typing_ms / TICK.as_millis() as u32 + 4;
        // Olha para onde você está (o cursor).
        let (cx, _) = win::cursor_pos();
        if (cx - self.x).abs() > 4.0 {
            self.facing_right = cx > self.x;
        }

        self.bubble_kind = "speech";
        self.bubble_seq += 1;
        self.bubble_text = text;
        self.bubble_task = task;
        self.bubble_left = ((typing_ms as f64 / 1000.0 + read_secs) * TICKS_PER_SEC as f64) as u32;
        self.sent_bubble_pos = None;
        self.bubble_tail = -1.0;
        self.last_spoke = Instant::now();
    }

    /// "!" sobre a cabeça: percebeu algo e está vindo falar.
    fn show_emote(&mut self) {
        self.bubble_kind = "emote";
        self.bubble_seq += 1;
        self.bubble_text = "!".into();
        self.bubble_task = None;
        self.bubble_left = 6 * TICKS_PER_SEC; // some sozinho se algo der errado
        self.sent_bubble_pos = None;
        self.bubble_tail = -1.0;
    }

    fn cancel_speech(&mut self) {
        self.delivering = None;
        self.hide_bubble();
        if matches!(self.mode, Mode::Approaching { .. } | Mode::Talking) {
            self.enter_idle();
        }
    }

    fn hide_bubble(&mut self) {
        self.bubble_left = 0;
        self.emit_bubble(false);
    }

    fn emit_bubble(&self, visible: bool) {
        let payload = BubblePayload {
            visible,
            kind: self.bubble_kind,
            seq: self.bubble_seq,
            text: self.bubble_text.clone(),
            task: self.bubble_task.clone(),
            tail: self.bubble_tail,
            type_ms: TYPE_MS_PER_CHAR,
        };
        let _ = self.app.emit_to("bubble", "bubble", payload);
    }

    fn step_bubble(&mut self) {
        if self.bubble_left == 0 {
            return;
        }
        self.bubble_left -= 1;
        if self.bubble_left == 0 {
            self.emit_bubble(false);
            return;
        }
        // Balão centralizado acima da cabeça, sem sair da tela.
        let bx = (self.x - self.bw / 2.0).clamp(self.area.left, (self.area.right - self.bw).max(self.area.left));
        let by = (self.y - self.h - self.bh + 4.0 * self.px).max(self.area.top);
        let pos = (bx.round() as i32, by.round() as i32);
        if self.sent_bubble_pos != Some(pos) {
            let _ = self.bubble.set_position(PhysicalPosition::new(pos.0, pos.1));
            self.sent_bubble_pos = Some(pos);
        }
        let tail = ((self.x - bx) / self.bubble_scale).round();
        if (tail - self.bubble_tail).abs() >= 1.0 {
            self.bubble_tail = tail;
            self.emit_bubble(true);
        }
    }

    // ------------------------------------------------------------ saída

    fn render(&mut self) {
        let pos = ((self.x - self.win_w / 2.0).round() as i32, (self.y - self.win_h).round() as i32);
        if self.sent_pos != Some(pos) {
            let _ = self.pet.set_position(PhysicalPosition::new(pos.0, pos.1));
            self.sent_pos = Some(pos);
        }
        let frame = FramePayload {
            frame: self.current_frame(),
            flip: self.facing_right,
            visible: self.visible,
            squash: (self.squash * 100.0).round() as i32,
        };
        if self.sent_frame.as_ref() != Some(&frame) {
            let _ = self.app.emit_to("pet", "pet-frame", frame.clone());
            self.sent_frame = Some(frame);
        }
    }
}

#[derive(Clone, Copy)]
enum Pool {
    /// Lembrete comum; o número é quantas vezes essa tarefa já foi lembrada.
    Remind(u32),
    WelcomeBack,
    NewTop,
    Done,
    AllDone,
    Empty,
}

fn top_of(d: &Data) -> Option<(u64, String)> {
    d.top_task().map(|t| (t.id, t.title.clone()))
}
