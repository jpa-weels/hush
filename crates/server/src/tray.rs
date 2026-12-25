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

use addns::i18n::{Lang, StartError, StartKind, Text};
use addns::tx;
use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;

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
fn show_code(code: String, intro: Text, lang: Lang) {
    let text = tx!(
        "{}\n\nUse este código para criar seu login: {}",
        "{}\n\nUse this code to create your login: {}",
        "{}\n\nUsa este código para crear tu acceso: {}",
        intro.get(lang),
        code
    );
    std::thread::spawn(move || message(text.get(lang), false));
}

/// Language of Windows, for messages shown before the server has started
/// (the install's language is in its database).
fn os_lang() -> Lang {
    // primary language id: the low 10 bits of the LANGID
    match unsafe { GetUserDefaultUILanguage() } & 0x3ff {
        0x16 => Lang::Pt,
        0x0a => Lang::Es,
        _ => Lang::En,
    }
}

fn blocking_text(paused: bool) -> Text {
    if paused {
        Text::new("Ativar bloqueio", "Turn blocking on", "Activar bloqueo")
    } else {
        Text::new("Desativar bloqueio", "Turn blocking off", "Desactivar bloqueo")
    }
}

fn tooltip(paused: bool, lang: Lang) -> String {
    let t = if paused {
        tx!("{} · bloqueio desativado", "{} · blocking off", "{} · bloqueo desactivado", APP)
    } else {
        tx!("{} · bloqueando anúncios", "{} · blocking ads", "{} · bloqueando anuncios", APP)
    };
    t.get(lang).to_string()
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
    open: MenuItem,
    toggle: MenuItem,
    autostart: CheckMenuItem,
    reset: MenuItem,
    quit: MenuItem,
    info_panel: MenuItem,
    info_dns: MenuItem,
    panel_url: String,
    dns_ip: String,
    /// What the menu shows now: (paused, language). `None` before the first refresh.
    shown: Option<(bool, Lang)>,
}

impl Items {
    /// Mirrors the pause state and the language, which the panel can also change.
    fn refresh(&mut self, running: &Running) {
        let now = (running.state.paused_until().is_some(), running.state.lang.get());
        if self.shown == Some(now) {
            return;
        }
        let (paused, lang) = now;
        if self.shown.map(|(_, l)| l) != Some(lang) {
            self.open.set_text(Text::new("Mostrar painel", "Show panel", "Mostrar panel").get(lang));
            self.autostart.set_text(Text::new("Iniciar com o Windows", "Start with Windows", "Iniciar con Windows").get(lang));
            self.reset.set_text(Text::new("Redefinir senha do painel…", "Reset panel password…", "Restablecer contraseña del panel…").get(lang));
            self.quit.set_text(Text::new("Sair", "Quit", "Salir").get(lang));
            self.info_panel.set_text(tx!("Painel: {}", "Panel: {}", "Panel: {}", self.panel_url).get(lang));
            self.info_dns.set_text(tx!("DNS para os aparelhos: {}", "DNS for devices: {}", "DNS para los dispositivos: {}", self.dns_ip).get(lang));
        }
        self.shown = Some(now);
        self.toggle.set_text(blocking_text(paused).get(lang));
        let _ = self.tray.set_icon(Some(icon(paused)));
        let _ = self.tray.set_tooltip(Some(tooltip(paused, lang)));
    }
}

pub fn main() {
    use_exe_folder();
    init_log();

    let rt = match tokio::runtime::Runtime::new() {
        Ok(rt) => rt,
        Err(e) => return message(tx!("Não consegui iniciar: {}", "Could not start: {}", "No pude iniciar: {}", e).get(os_lang()), true),
    };
    let running = match rt.block_on(crate::start()) {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("{e:#}");
            let lang = os_lang();
            let start = e.chain().find_map(|c| c.downcast_ref::<StartError>());
            let detail = match start {
                Some(s) => s.text.get(lang).to_string(),
                None => format!("{e:#}"),
            };
            let hint = match start.map(|s| s.kind) {
                Some(StartKind::Panel) => Text::new(
                    "\n\nOutros programas usam essa porta e as seguintes. Feche algum deles, ou mude a porta na linha http_listen do config.toml, na pasta do Hush.exe.",
                    "\n\nOther programs are using this port and the next ones. Close one of them, or change the port in the http_listen line of config.toml, in the Hush.exe folder.",
                    "\n\nOtros programas usan este puerto y los siguientes. Cierra alguno, o cambia el puerto en la línea http_listen de config.toml, en la carpeta de Hush.exe.",
                ),
                Some(StartKind::Dns) => Text::new(
                    "\n\nTalvez outro programa já use a porta 53 (outro DNS, Docker ou o próprio Hush já aberto).",
                    "\n\nAnother program may already use port 53 (another DNS, Docker or Hush itself already open).",
                    "\n\nQuizás otro programa ya usa el puerto 53 (otro DNS, Docker o el propio Hush ya abierto).",
                ),
                None => Text::same(""),
            };
            let text = tx!("O {} não conseguiu iniciar.\n\n{}{}", "{} could not start.\n\n{}{}", "{} no pudo iniciar.\n\n{}{}", APP, detail, hint.get(lang));
            return message(text.get(lang), true);
        }
    };

    let dns_ip = addns::config::lan_ip().map(|ip| ip.to_string()).unwrap_or_else(|| "127.0.0.1".into());

    let lang = || running.state.lang.get();
    // texts are filled in by Items::refresh, in the install's language
    let menu = Menu::new();
    let open = MenuItem::new("", true, None);
    let toggle = MenuItem::new("", true, None);
    let autostart = CheckMenuItem::new("", true, autostart_enabled(), None);
    let reset = MenuItem::new("", true, None);
    let quit = MenuItem::new("", true, None);
    let info_panel = MenuItem::new("", false, None);
    let info_dns = MenuItem::new("", false, None);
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
        .with_tooltip(tooltip(false, lang()))
        .with_icon(icon(false))
        .build()
    {
        Ok(t) => t,
        Err(e) => {
            let text = tx!("Não consegui criar o ícone na barra de tarefas: {}", "Could not create the taskbar icon: {}", "No pude crear el ícono en la barra de tareas: {}", e);
            return message(text.get(lang()), true);
        }
    };
    let mut items = Items {
        tray,
        open,
        toggle,
        autostart,
        reset,
        quit,
        info_panel,
        info_dns,
        panel_url: running.panel_url.clone(),
        dns_ip,
        shown: None,
    };
    items.refresh(&running);

    if let Some(old) = running.panel_moved_from {
        let text = tx!(
            "A porta {} já estava em uso por outro programa, então o painel agora abre em:\n\n{}\n\nEsse endereço fica guardado no config.toml, na pasta do Hush.exe, e também aparece no menu do ícone.",
            "Port {} was already used by another program, so the panel now opens at:\n\n{}\n\nThis address is saved in config.toml, in the Hush.exe folder, and also shows in the icon menu.",
            "El puerto {} ya lo usaba otro programa, así que el panel ahora abre en:\n\n{}\n\nEsta dirección queda guardada en config.toml, en la carpeta de Hush.exe, y también aparece en el menú del ícono.",
            old,
            running.panel_url
        );
        message(text.get(lang()), false);
    }

    // First run: there is no login yet, so open the panel and show the code.
    if let Some(code) = running.api.setup_code() {
        open_url(&running.panel_url);
        show_code(code, Text::new("Primeiro acesso ao painel.", "First access to the panel.", "Primer acceso al panel."), lang());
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
            if ev.id == *items.open.id() {
                open_url(&running.panel_url);
            } else if ev.id == *items.toggle.id() {
                if running.state.paused_until().is_some() {
                    running.state.resume();
                } else {
                    running.state.pause_for(None);
                }
                items.refresh(&running);
            } else if ev.id == *items.autostart.id() {
                let want = items.autostart.is_checked();
                if let Err(e) = set_autostart(want) {
                    items.autostart.set_checked(!want);
                    let text = tx!("Não consegui mudar o início com o Windows: {}", "Could not change starting with Windows: {}", "No pude cambiar el inicio con Windows: {}", e);
                    message(text.get(lang()), true);
                }
            } else if ev.id == *items.reset.id() {
                let ask = Text::new(
                    "Esqueceu a senha?\n\nIsso apaga o login do painel e gera um código novo para criar outro. O bloqueio e as configurações continuam iguais.\n\nContinuar?",
                    "Forgot the password?\n\nThis deletes the panel login and makes a new code to create another one. Blocking and settings stay the same.\n\nContinue?",
                    "¿Olvidaste la contraseña?\n\nEsto borra el acceso al panel y genera un código nuevo para crear otro. El bloqueo y los ajustes siguen igual.\n\n¿Continuar?",
                );
                if confirm(ask.get(lang())) {
                    match rt.block_on(running.api.reset_access()) {
                        Ok(code) => {
                            open_url(&running.panel_url);
                            show_code(code, Text::new("Acesso ao painel redefinido.", "Panel access reset.", "Acceso al panel restablecido."), lang());
                        }
                        Err(e) => {
                            let text = tx!("Não consegui redefinir a senha: {:#}", "Could not reset the password: {:#}", "No pude restablecer la contraseña: {:#}", e);
                            message(text.get(lang()), true);
                        }
                    }
                }
            } else if ev.id == *items.quit.id() {
                unsafe { PostQuitMessage(0) };
            }
        }
    }

    tracing::info!("encerrando");
    rt.block_on(running.state.log.flush());
    drop(items);
}
