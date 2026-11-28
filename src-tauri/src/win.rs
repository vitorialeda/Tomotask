//! Chamadas Win32 que o Tauri não expõe.
//!
//! Os HWNDs chegam como `isize` para não depender da versão exata do crate
//! `windows` usada internamente pelo Tauri.

use std::ffi::c_void;
use windows::core::w;
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetLastInputInfo, LASTINPUTINFO, VK_LBUTTON, VK_RBUTTON,
};
use windows::Win32::UI::Shell::{
    SHQueryUserNotificationState, QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetClassNameW, GetCursorPos, GetSystemMetrics, GetWindow, GetWindowLongPtrW,
    IsWindowVisible, SetWindowLongPtrW, SetWindowPos, SystemParametersInfoW, GWLP_HWNDPARENT,
    GWL_EXSTYLE, GW_HWNDNEXT, HWND_BOTTOM, SM_SWAPBUTTON, SPI_GETWORKAREA, SWP_ASYNCWINDOWPOS,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TRANSPARENT,
};

fn hwnd(raw: isize) -> HWND {
    HWND(raw as *mut c_void)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

/// Área útil do monitor principal (sem a barra de tarefas), em pixels físicos.
pub fn work_area() -> Rect {
    let mut r = RECT::default();
    unsafe {
        let _ = SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some(&mut r as *mut RECT as *mut c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
    }
    Rect { left: r.left as f64, top: r.top as f64, right: r.right as f64, bottom: r.bottom as f64 }
}

pub fn cursor_pos() -> (f64, f64) {
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    (p.x as f64, p.y as f64)
}

/// Botão principal do mouse pressionado (respeita mouse de canhoto).
pub fn primary_button_down() -> bool {
    unsafe {
        let swapped = GetSystemMetrics(SM_SWAPBUTTON) != 0;
        let vk = if swapped { VK_RBUTTON } else { VK_LBUTTON };
        (GetAsyncKeyState(vk.0 as i32) as u16 & 0x8000) != 0
    }
}

/// Milissegundos desde o último input (teclado/mouse) do usuário.
pub fn idle_ms() -> u32 {
    let mut lii = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    unsafe {
        if GetLastInputInfo(&mut lii).as_bool() {
            GetTickCount().wrapping_sub(lii.dwTime)
        } else {
            0
        }
    }
}

/// Há um app em tela cheia (jogo, vídeo, apresentação) em primeiro plano?
pub fn fullscreen_app_running() -> bool {
    match unsafe { SHQueryUserNotificationState() } {
        Ok(state) => {
            state == QUNS_BUSY || state == QUNS_RUNNING_D3D_FULL_SCREEN || state == QUNS_PRESENTATION_MODE
        }
        Err(_) => false,
    }
}

/// Garante os estilos de uma janela "fantasma" (pet/balão): não ativa ao
/// clicar, fora do Alt+Tab e, opcionalmente, transparente ao mouse.
/// Lê o estilo atual a cada chamada, então se corrige sozinha caso o Tauri
/// reescreva os estilos.
pub fn ensure_overlay_style(raw: isize, click_through: bool) {
    let h = hwnd(raw);
    unsafe {
        let cur = GetWindowLongPtrW(h, GWL_EXSTYLE);
        let mut want = cur | (WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0) as isize;
        let ct = (WS_EX_TRANSPARENT.0 | WS_EX_LAYERED.0) as isize;
        if click_through {
            want |= ct;
        } else {
            want &= !ct;
        }
        if want != cur {
            SetWindowLongPtrW(h, GWL_EXSTYLE, want);
        }
    }
}

/// Faz a janela "pertencer" à área de trabalho (Progman) e a manda para o
/// fundo da pilha, logo acima do papel de parede. O `alwaysOnBottom` do Tauri
/// a mantém lá quando ela é clicada.
pub fn pin_to_desktop(raw: isize) -> bool {
    let h = hwnd(raw);
    unsafe {
        let pinned = match FindWindowW(w!("Progman"), None) {
            Ok(progman) if !progman.is_invalid() => {
                SetWindowLongPtrW(h, GWLP_HWNDPARENT, progman.0 as isize);
                true
            }
            _ => false,
        };
        let _ = SetWindowPos(h, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        pinned
    }
}

/// Se alguma janela visível ficou entre o widget e a área de trabalho
/// (acontece ao sair do Win+D), devolve o widget para o fundo.
/// Como o dono é o Progman, HWND_BOTTOM o coloca logo acima dele.
pub fn keep_at_bottom(raw: isize) {
    let h = hwnd(raw);
    unsafe {
        let mut next = GetWindow(h, GW_HWNDNEXT);
        while let Ok(n) = next {
            if n.is_invalid() {
                return;
            }
            let mut class = [0u16; 32];
            let len = GetClassNameW(n, &mut class).max(0) as usize;
            let class = String::from_utf16_lossy(&class[..len]);
            if class == "Progman" || class == "WorkerW" {
                return; // nada no meio: está certo
            }
            if IsWindowVisible(n).as_bool() {
                let _ = SetWindowPos(
                    h,
                    Some(HWND_BOTTOM),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
                );
                return;
            }
            next = GetWindow(n, GW_HWNDNEXT);
        }
    }
}
