mod commands;
mod pet;
mod store;
mod win;

use std::sync::atomic::Ordering;
use store::AppState;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewWindowBuilder, WindowEvent,
};

/// O WebView2 (Chromium) pausa a pintura e os timers de janelas que ele julga
/// "escondidas" (sem foco, cobertas, tela apagada/bloqueada). O pet e o balão
/// nunca recebem foco, então sem isso o balão só se redesenhava quando o
/// usuário mexia no pet. As três primeiras features são o padrão do wry, que
/// este valor substitui. Todas as janelas precisam usar os mesmos argumentos.
const BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,CalculateNativeWinOcclusion \
     --disable-background-timer-throttling --disable-renderer-backgrounding \
     --disable-backgrounding-occluded-windows";

pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            commands::get_data,
            commands::add_task,
            commands::set_done,
            commands::rename_task,
            commands::delete_task,
            commands::clear_done,
            commands::reorder_tasks,
            commands::set_reminder_minutes,
            commands::ui_log,
        ])
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            app.manage(AppState::load(dir));
            // As janelas têm `"create": false` no tauri.conf.json: só são
            // criadas depois do estado existir, senão o widget pede os dados
            // antes da hora.
            for cfg in app.config().app.windows.clone() {
                WebviewWindowBuilder::from_config(app.handle(), &cfg)?
                    .additional_browser_args(BROWSER_ARGS)
                    .build()?;
            }
            setup_widget(app.handle())?;
            setup_tray(app.handle())?;
            pet::spawn(app.handle().clone())?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("erro ao iniciar o PettyTask");
}

/// Widget de tarefas: restaura posição/tamanho, prende na área de trabalho e
/// guarda mudanças de posição.
fn setup_widget(app: &AppHandle) -> tauri::Result<()> {
    let widget = app.get_webview_window("widget").expect("janela widget");
    let settings = app.state::<AppState>().data.lock().unwrap().settings.clone();

    if let (Some(w), Some(h)) = (settings.widget_w, settings.widget_h) {
        widget.set_size(PhysicalSize::new(w, h))?;
    }
    let size = widget.outer_size()?;
    let saved = match (settings.widget_x, settings.widget_y) {
        (Some(x), Some(y)) => Some((x, y)),
        _ => None,
    };
    // Só usa a posição salva se ela ainda cair em algum monitor.
    let on_screen = saved.filter(|(x, y)| {
        widget.available_monitors().unwrap_or_default().iter().any(|m| {
            let (p, s) = (m.position(), m.size());
            *x + 40 >= p.x && *x < p.x + s.width as i32 && *y >= p.y && *y < p.y + s.height as i32
        })
    });
    let (x, y) = on_screen.unwrap_or_else(|| {
        let area = win::work_area();
        let margin = (24.0 * widget.scale_factor().unwrap_or(1.0)) as i32;
        (area.right as i32 - size.width as i32 - margin, area.top as i32 + margin)
    });
    widget.set_position(PhysicalPosition::new(x, y))?;
    widget.show()?;
    win::pin_to_desktop(widget.hwnd()?.0 as isize);

    let handle = app.clone();
    widget.on_window_event(move |event| {
        let state = handle.state::<AppState>();
        match event {
            WindowEvent::Moved(p) => {
                if let Ok(mut d) = state.data.lock() {
                    d.settings.widget_x = Some(p.x);
                    d.settings.widget_y = Some(p.y);
                }
                state.dirty.store(true, Ordering::Relaxed);
            }
            WindowEvent::Resized(s) if s.width > 0 && s.height > 0 => {
                if let Ok(mut d) = state.data.lock() {
                    d.settings.widget_w = Some(s.width);
                    d.settings.widget_h = Some(s.height);
                }
                state.dirty.store(true, Ordering::Relaxed);
            }
            // Alt+F4 no widget não fecha o app; para sair, use a bandeja.
            WindowEvent::CloseRequested { api, .. } => api.prevent_close(),
            _ => {}
        }
    });
    Ok(())
}

fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let settings = app.state::<AppState>().data.lock().unwrap().settings.clone();

    let remind = MenuItem::with_id(app, "remind", "Lembrar agora", true, None::<&str>)?;
    let pause =
        CheckMenuItem::with_id(app, "pause", "Pausar lembretes", true, settings.reminders_paused, None::<&str>)?;
    let hide = CheckMenuItem::with_id(app, "hide_pet", "Esconder o pet", true, settings.pet_hidden, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", "Sair", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&remind, &pause, &hide, &sep, &quit])?;

    let mut tray = TrayIconBuilder::with_id("main")
        .tooltip("PettyTask")
        .menu(&menu)
        .show_menu_on_left_click(true);
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.on_menu_event(move |app, event| {
        let state = app.state::<AppState>();
        match event.id().as_ref() {
            "remind" => state.remind_now.store(true, Ordering::Relaxed),
            "pause" | "hide_pet" => {
                let snapshot = {
                    let mut d = state.data.lock().unwrap();
                    if event.id().as_ref() == "pause" {
                        d.settings.reminders_paused = !d.settings.reminders_paused;
                        let _ = pause.set_checked(d.settings.reminders_paused);
                    } else {
                        d.settings.pet_hidden = !d.settings.pet_hidden;
                        let _ = hide.set_checked(d.settings.pet_hidden);
                    }
                    d.clone()
                };
                state.save();
                let _ = app.emit("data-changed", &snapshot);
            }
            "quit" => {
                state.save();
                app.exit(0);
            }
            _ => {}
        }
    })
    .build(app)?;
    Ok(())
}
