//! Windows: runs the server in the background with an icon in the tray.
//! Right click: open the panel, turn blocking off/on, start with Windows, quit.

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::ptr::null_mut;

use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, MessageBoxW, PostQuitMessage, SetTimer, TranslateMessage, IDYES, MB_ICONERROR,
    MB_ICONINFORMATION, MB_ICONWARNING, MB_OK, MB_YESNO, MSG, SW_SHOWNORMAL, WM_TIMER,
};

use crate::Running;

const APP: &str = "Hush";
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const ICON_ON: &[u8] = include_bytes!("../assets/tray-on.rgba");
const ICON_OFF: &[u8] = include_bytes!("../assets/tray-off.rgba");

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

fn message(text: &str, error: bool) {
    let flags = MB_OK | if error { MB_ICONERROR } else { MB_ICONINFORMATION };
    unsafe { MessageBoxW(null_mut(), wide(text).as_ptr(), wide(APP).as_ptr(), flags) };
}

fn confirm(text: &str) -> bool {
    unsafe { MessageBoxW(null_mut(), wide(text).as_ptr(), wide(APP).as_ptr(), MB_YESNO | MB_ICONWARNING) == IDYES }
}

/// Shows the setup code without blocking the tray.
fn show_code(code: String, intro: &'static str) {
    std::thread::spawn(move || message(&format!("{intro}\n\nUse este código para criar seu login: {code}"), false));
}

fn open_url(url: &str) {
    unsafe { ShellExecuteW(null_mut(), wide("open").as_ptr(), wide(url).as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL) };
}

fn icon(paused: bool) -> Icon {
    Icon::from_rgba(if paused { ICON_OFF } else { ICON_ON }.to_vec(), 32, 32).expect("ícone")
}

fn exe_path() -> String {
    std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default()
}

fn autostart_enabled() -> bool {
    let key = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
    key.open_subkey(RUN_KEY)
        .and_then(|k| k.get_value::<String, _>(APP))
        .map(|v| v.trim_matches('"').eq_ignore_ascii_case(&exe_path()))
        .unwrap_or(false)
}

fn set_autostart(on: bool) -> std::io::Result<()> {
    let key = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
    let (run, _) = key.create_subkey(RUN_KEY)?;
    if on {
        run.set_value(APP, &format!("\"{}\"", exe_path()))
    } else {
        match run.delete_value(APP) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }
}

/// Started with Windows the working folder is System32: data and config
/// must live next to the exe instead.
fn use_exe_folder() {
    if let Some(dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf())) {
        let _ = std::env::set_current_dir(dir);
    }
}

fn init_log() {
    let file = std::fs::OpenOptions::new().create(true).append(true).open("hush.log");
    let builder = tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .with_ansi(false);
    match file {
        Ok(f) => builder.with_writer(std::sync::Mutex::new(f)).init(),
        Err(_) => builder.init(),
    }
}

struct Items {
    tray: TrayIcon,
    toggle: MenuItem,
    paused_shown: bool,
}

impl Items {
    /// Mirrors the pause state, which the panel can also change.
    fn refresh(&mut self, running: &Running) {
        let paused = running.state.paused_until().is_some();
        if paused == self.paused_shown {
            return;
        }
        self.paused_shown = paused;
        self.toggle.set_text(if paused { "Ativar bloqueio" } else { "Desativar bloqueio" });
        let _ = self.tray.set_icon(Some(icon(paused)));
        let tip = if paused { format!("{APP} · bloqueio desativado") } else { format!("{APP} · bloqueando anúncios") };
        let _ = self.tray.set_tooltip(Some(tip));
    }
}

pub fn main() {
    use_exe_folder();
    init_log();

    let rt = match tokio::runtime::Runtime::new() {
        Ok(rt) => rt,
        Err(e) => return message(&format!("Não consegui iniciar: {e}"), true),
    };
    let running = match rt.block_on(crate::start()) {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("{e:#}");
            let text = format!("{e:#}");
            let hint = if text.contains("painel") {
                "\n\nOutros programas usam essa porta e as seguintes. Feche algum deles, ou mude a porta na linha http_listen do config.toml, na pasta do Hush.exe."
            } else if text.contains("53") {
                "\n\nTalvez outro programa já use a porta 53 (outro DNS, Docker ou o próprio Hush já aberto)."
            } else {
                ""
            };
            return message(&format!("O {APP} não conseguiu iniciar.\n\n{e:#}{hint}"), true);
        }
    };

    let dns_ip = addns::config::lan_ip().map(|ip| ip.to_string()).unwrap_or_else(|| "127.0.0.1".into());

    let menu = Menu::new();
    let open = MenuItem::new("Mostrar painel", true, None);
    let toggle = MenuItem::new("Desativar bloqueio", true, None);
    let autostart = CheckMenuItem::new("Iniciar com o Windows", true, autostart_enabled(), None);
    let reset = MenuItem::new("Redefinir senha do painel…", true, None);
    let quit = MenuItem::new("Sair", true, None);
    let info_panel = MenuItem::new(format!("Painel: {}", running.panel_url), false, None);
    let info_dns = MenuItem::new(format!("DNS para os aparelhos: {dns_ip}"), false, None);
    let _ = menu.append_items(&[
        &open,
        &toggle,
        &autostart,
        &PredefinedMenuItem::separator(),
        &info_panel,
        &info_dns,
        &PredefinedMenuItem::separator(),
        &reset,
        &quit,
    ]);

    let tray = match TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .with_tooltip(format!("{APP} · bloqueando anúncios"))
        .with_icon(icon(false))
        .build()
    {
        Ok(t) => t,
        Err(e) => return message(&format!("Não consegui criar o ícone na barra de tarefas: {e}"), true),
    };
    let mut items = Items { tray, toggle, paused_shown: false };
    items.refresh(&running);

    if let Some(old) = running.panel_moved_from {
        message(
            &format!(
                "A porta {old} já estava em uso por outro programa, então o painel agora abre em:\n\n{}\n\nEsse endereço fica guardado no config.toml, na pasta do Hush.exe, e também aparece no menu do ícone.",
                running.panel_url
            ),
            false,
        );
    }

    // First run: there is no login yet, so open the panel and show the code.
    if let Some(code) = running.api.setup_code() {
        open_url(&running.panel_url);
        show_code(code, "Primeiro acesso ao painel.");
    }

    let menu_rx = MenuEvent::receiver();
    let tray_rx = TrayIconEvent::receiver();
    unsafe { SetTimer(null_mut(), 0, 2000, None) };
    let mut msg: MSG = unsafe { std::mem::zeroed() };
    loop {
        let r = unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) };
        if r <= 0 {
            break;
        }
        unsafe {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        if msg.message == WM_TIMER {
            items.refresh(&running);
        }
        while let Ok(ev) = tray_rx.try_recv() {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = ev {
                open_url(&running.panel_url);
            }
        }
        while let Ok(ev) = menu_rx.try_recv() {
            if ev.id == *open.id() {
                open_url(&running.panel_url);
            } else if ev.id == *items.toggle.id() {
                if running.state.paused_until().is_some() {
                    running.state.resume();
                } else {
                    running.state.pause_for(None);
                }
                items.refresh(&running);
            } else if ev.id == *autostart.id() {
                let want = autostart.is_checked();
                if let Err(e) = set_autostart(want) {
                    autostart.set_checked(!want);
                    message(&format!("Não consegui mudar o início com o Windows: {e}"), true);
                }
            } else if ev.id == *reset.id() {
                if confirm("Esqueceu a senha?\n\nIsso apaga o login do painel e gera um código novo para criar outro. O bloqueio e as configurações continuam iguais.\n\nContinuar?") {
                    match rt.block_on(running.api.reset_access()) {
                        Ok(code) => {
                            open_url(&running.panel_url);
                            show_code(code, "Acesso ao painel redefinido.");
                        }
                        Err(e) => message(&format!("Não consegui redefinir a senha: {e:#}"), true),
                    }
                }
            } else if ev.id == *quit.id() {
                unsafe { PostQuitMessage(0) };
            }
        }
    }

    tracing::info!("encerrando");
    rt.block_on(running.state.log.flush());
    drop(items);
}
