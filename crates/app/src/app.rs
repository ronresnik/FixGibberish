//! The menu-bar app: owns the tray menu, the global shortcut, the popup and
//! the detection → suggest → fix → switch-layout state machine. Everything in
//! here runs on the main (UI) thread.

use std::str::FromStr;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use gibberishfix_core::{dominant_layout, Detector, Layout, Pair, Run, Verdict};
use global_hotkey::hotkey::HotKey;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use tao::event::{Event, StartCause};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{TrayIcon, TrayIconBuilder};

use crate::command::Command;
use crate::config::{Config, APP_NAME};
use crate::fixer::{self, Job, Outcome};
use crate::hotkeys;
use crate::platform::{self, Popup};
use crate::shared::{MonitorEvent, PopupAction, Shared};

const SUGGESTION_TTL: Duration = Duration::from_secs(8);
const INFO_TTL: Duration = Duration::from_millis(2600);
/// Let a menu / Raycast window close and focus return before acting.
const EXTERNAL_TRIGGER_DELAY: Duration = Duration::from_millis(250);
const PREVIEW_MAX_CHARS: usize = 70;

#[derive(Debug)]
pub enum UserEvent {
    Monitor(MonitorEvent),
    Menu(MenuEvent),
    HotKey(GlobalHotKeyEvent),
    Popup(PopupAction),
    Command(Command),
    FixDone { outcome: Outcome, auto: bool, generation: u64 },
}

struct Items {
    status: MenuItem,
    fix: MenuItem,
    convert_clipboard: MenuItem,
    auto_detect: CheckMenuItem,
    auto_correct: CheckMenuItem,
    switch_layout: CheckMenuItem,
    login: CheckMenuItem,
    hotkeys: Vec<CheckMenuItem>,
    languages: Vec<CheckMenuItem>,
    permissions: MenuItem,
    about: MenuItem,
    quit: MenuItem,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PopupKind {
    Suggestion,
    Info,
}

struct LastFix {
    /// Buffer contents right after the fix; if unchanged, the hotkey undoes.
    buffer_after: String,
    run: Run,
}

struct App {
    cfg: Config,
    detector: Detector,
    shared: Arc<Shared>,
    proxy: EventLoopProxy<UserEvent>,
    _tray: TrayIcon,
    items: Items,
    hotkey_manager: Option<GlobalHotKeyManager>,
    hotkey: Option<HotKey>,
    popup: Popup,
    popup_kind: Option<PopupKind>,
    popup_deadline: Option<Instant>,
    /// User dismissed / undid: don't nag again until the caret moves.
    suppressed: bool,
    last_fix: Option<LastFix>,
    busy: bool,
    monitor_active: bool,
}

pub fn run() -> ! {
    #[allow(unused_mut)]
    let mut event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    #[cfg(target_os = "macos")]
    {
        use tao::platform::macos::{ActivationPolicy, EventLoopExtMacOS};
        event_loop.set_activation_policy(ActivationPolicy::Accessory);
    }
    let proxy = event_loop.create_proxy();

    // Library callbacks may fire on other threads; forward them to the loop.
    let p = Mutex::new(proxy.clone());
    MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
        let _ = crate::shared::lock(&p).send_event(UserEvent::Menu(e));
    })));
    let p = Mutex::new(proxy.clone());
    GlobalHotKeyEvent::set_event_handler(Some(move |e| {
        let _ = crate::shared::lock(&p).send_event(UserEvent::HotKey(e));
    }));
    let p = Mutex::new(proxy.clone());
    platform::start_command_listener(Box::new(move |c| {
        let _ = crate::shared::lock(&p).send_event(UserEvent::Command(c));
    }));

    let mut app: Option<App> = None;
    event_loop.run(move |event, _target, control_flow| {
        match event {
            // UI objects must be created once the loop is running (macOS).
            Event::NewEvents(StartCause::Init) => app = Some(App::new(proxy.clone())),
            Event::UserEvent(ev) => {
                if let Some(app) = app.as_mut() {
                    app.handle(ev);
                }
            }
            #[cfg(target_os = "macos")]
            Event::Opened { urls } => {
                if let Some(app) = app.as_mut() {
                    for url in urls {
                        if let Some(cmd) = Command::from_url(url.as_str()) {
                            app.handle(UserEvent::Command(cmd));
                        }
                    }
                }
            }
            _ => {}
        }
        *control_flow = match app.as_mut().and_then(App::tick) {
            Some(deadline) => ControlFlow::WaitUntil(deadline),
            None => ControlFlow::Wait,
        };
    })
}

impl App {
    fn new(proxy: EventLoopProxy<UserEvent>) -> Self {
        let cfg = Config::load();
        let shared = Arc::new(Shared::new());

        let items = Items {
            status: MenuItem::new("Starting…", false, None),
            fix: MenuItem::new(fix_label(&cfg.hotkey), true, None),
            convert_clipboard: MenuItem::new("Convert Clipboard Text", true, None),
            auto_detect: CheckMenuItem::new("Detect Wrong Layout While Typing", true, cfg.auto_detect, None),
            auto_correct: CheckMenuItem::new("Fix Automatically When Certain", true, cfg.auto_correct, None),
            switch_layout: CheckMenuItem::new("Switch Keyboard After Fixing", true, cfg.switch_layout, None),
            login: CheckMenuItem::new(
                "Launch at Login",
                platform::login_item_supported(),
                platform::login_item_enabled(),
                None,
            ),
            hotkeys: hotkeys::PRESETS
                .iter()
                .map(|p| CheckMenuItem::new(p.label, true, p.spec.eq_ignore_ascii_case(&cfg.hotkey), None))
                .collect(),
            languages: Pair::ALL
                .iter()
                .map(|&p| CheckMenuItem::new(p.to_string(), true, cfg.profiles().contains(p), None))
                .collect(),
            permissions: MenuItem::new("Grant Permissions…", true, None),
            about: MenuItem::new(format!("About {APP_NAME} {}", env!("CARGO_PKG_VERSION")), true, None),
            quit: MenuItem::new(format!("Quit {APP_NAME}"), true, None),
        };

        let shortcut_menu = Submenu::new("Shortcut", true);
        for item in &items.hotkeys {
            let _ = shortcut_menu.append(item);
        }
        let languages_menu = Submenu::new("Languages", true);
        for item in &items.languages {
            let _ = languages_menu.append(item);
        }
        let menu = Menu::new();
        let sep = || PredefinedMenuItem::separator();
        let _ = menu.append_items(&[
            &items.status,
            &sep(),
            &items.fix,
            &items.convert_clipboard,
            &sep(),
            &items.auto_detect,
            &items.auto_correct,
            &items.switch_layout,
            &languages_menu,
            &shortcut_menu,
            &items.login,
            &sep(),
        ]);
        // Windows needs no permissions for hooks / SendInput.
        if cfg!(target_os = "macos") {
            let _ = menu.append(&items.permissions);
        }
        let _ = menu.append_items(&[&items.about, &items.quit]);

        let tray = TrayIconBuilder::new().with_menu(Box::new(menu)).with_tooltip(APP_NAME);
        // macOS: a template image adapts to light/dark menu bars.
        #[cfg(target_os = "macos")]
        let tray = tray.with_icon_templated(crate::icon::tray_icon());
        #[cfg(not(target_os = "macos"))]
        let tray = tray.with_icon(crate::icon::tray_icon());
        let tray = tray.build().expect("failed to create the menu-bar icon");

        let popup = {
            let p = Mutex::new(proxy.clone());
            Popup::new(shared.clone(), move |a| {
                let _ = crate::shared::lock(&p).send_event(UserEvent::Popup(a));
            })
        };

        let mut app = Self {
            cfg,
            detector: Detector::new(),
            shared: shared.clone(),
            proxy: proxy.clone(),
            _tray: tray,
            items,
            hotkey_manager: GlobalHotKeyManager::new().ok(),
            hotkey: None,
            popup,
            popup_kind: None,
            popup_deadline: None,
            suppressed: false,
            last_fix: None,
            busy: false,
            monitor_active: false,
        };

        let spec = app.cfg.hotkey.clone();
        if !app.register_hotkey(&spec) {
            app.info(
                "Shortcut unavailable",
                &format!("{} is taken by another app — pick another in the menu", hotkeys::label(&spec)),
            );
        }
        app.refresh_status();

        if !platform::can_monitor() || !platform::can_inject() {
            platform::request_permissions();
        }
        let p = Mutex::new(proxy);
        platform::start_keyboard_monitor(
            shared,
            Arc::new(move |e| {
                let _ = crate::shared::lock(&p).send_event(UserEvent::Monitor(e));
            }),
        );
        app
    }

    fn handle(&mut self, ev: UserEvent) {
        match ev {
            UserEvent::Monitor(e) => self.on_monitor(e),
            UserEvent::HotKey(e) => {
                if e.state == HotKeyState::Pressed && self.hotkey.is_some_and(|h| h.id() == e.id) {
                    self.request_fix(false, Duration::ZERO);
                }
            }
            UserEvent::Popup(PopupAction::Accept) => self.request_fix(false, Duration::ZERO),
            UserEvent::Popup(PopupAction::Dismiss) => {
                self.suppressed = true;
                self.hide_popup();
            }
            UserEvent::Menu(e) => self.on_menu(e),
            UserEvent::Command(c) => self.on_command(c),
            UserEvent::FixDone { outcome, auto, generation } => self.on_fix_done(outcome, auto, generation),
        }
    }

    /// Hide an expired popup; return the next wake-up deadline.
    fn tick(&mut self) -> Option<Instant> {
        if self.popup_deadline.is_some_and(|d| Instant::now() >= d) {
            self.hide_popup();
        }
        self.popup_deadline
    }

    // ----- typing / detection ------------------------------------------------

    fn on_monitor(&mut self, e: MonitorEvent) {
        match e {
            MonitorEvent::Boundary => self.evaluate(true),
            MonitorEvent::Shrunk => {
                if self.popup_kind == Some(PopupKind::Suggestion) {
                    self.evaluate(false);
                }
            }
            MonitorEvent::Cleared => {
                self.suppressed = false;
                if self.popup_kind == Some(PopupKind::Suggestion) {
                    self.hide_popup();
                }
            }
            MonitorEvent::Status { active } => {
                if active != self.monitor_active {
                    self.monitor_active = active;
                    self.refresh_status();
                }
            }
        }
    }

    /// The wrong-layout run at the end of the buffer, if any.
    fn wrong_run(&self) -> Option<Run> {
        let raw = {
            let t = self.shared.typing();
            if !t.usable_for(None) {
                return None;
            }
            let profiles = self.cfg.profiles();
            t.buf.fix_run(|text, from| self.detector.choose_target(text, from, profiles))?
        };
        self.detector.trim_correct_prefix(&raw)
    }

    fn evaluate(&mut self, allow_autofix: bool) {
        if !self.cfg.auto_detect || self.busy || self.suppressed {
            return;
        }
        let Some(run) = self.wrong_run() else {
            if self.popup_kind == Some(PopupKind::Suggestion) {
                self.hide_popup();
            }
            return;
        };
        let verdict = self.detector.assess_pair(&run.original, &run.converted, run.from, run.to).verdict;
        match verdict {
            Verdict::AutoFix if allow_autofix && self.cfg.auto_correct => {
                self.start_job(Job::Buffer(run), true, Duration::ZERO);
            }
            Verdict::Suggest | Verdict::AutoFix => {
                let title = format!("Meant {}? Click or press {}", run.to, hotkeys::label(&self.cfg.hotkey));
                self.show_popup(PopupKind::Suggestion, &title, &run.converted, SUGGESTION_TTL);
            }
            Verdict::Fine => {
                if self.popup_kind == Some(PopupKind::Suggestion) {
                    self.hide_popup();
                }
            }
        }
    }

    // ----- fixing ------------------------------------------------------------

    /// Hotkey / popup / menu / URL asked for a fix.
    fn request_fix(&mut self, selection_only: bool, delay: Duration) {
        if self.busy {
            return;
        }
        if !platform::can_inject() {
            platform::request_permissions();
            self.info(
                "Permission needed",
                "Allow GibberishFix in System Settings → Privacy & Security → Accessibility",
            );
            return;
        }
        if !selection_only {
            if let Some(job) = self.buffer_job() {
                self.start_job(job, false, delay);
                return;
            }
        }
        self.start_job(Job::Selection(self.cfg.profiles()), false, delay);
    }

    /// Fix (or undo the last fix of) what was just typed, if we can trust it.
    fn buffer_job(&mut self) -> Option<Job> {
        let front = platform::frontmost_pid();
        let (usable, text) = {
            let t = self.shared.typing();
            (t.usable_for(front), t.buf.text())
        };
        if !usable {
            return None;
        }
        if let Some(last) = self.last_fix.take() {
            if last.buffer_after == text {
                // Second press right after a fix: undo it.
                self.suppressed = true;
                let r = last.run;
                return Some(Job::Buffer(Run {
                    len: r.converted.chars().count(),
                    original: r.converted,
                    converted: r.original,
                    from: r.to,
                    to: r.from,
                }));
            }
        }
        let profiles = self.cfg.profiles();
        let raw = self.shared.typing().buf.fix_run(|text, from| self.detector.choose_target(text, from, profiles))?;
        // Prefer just the wrong words; if none look wrong, the user still
        // asked explicitly, so convert the whole trailing run.
        let run = self.detector.trim_correct_prefix(&raw).unwrap_or(raw);
        Some(Job::Buffer(run))
    }

    fn start_job(&mut self, job: Job, auto: bool, delay: Duration) {
        self.busy = true;
        self.hide_popup();
        let generation = self.shared.typing().generation;
        let proxy = self.proxy.clone();
        let spawned = thread::Builder::new().name("lf-fix".into()).spawn(move || {
            if !delay.is_zero() {
                thread::sleep(delay);
            }
            let outcome = fixer::run(job);
            let _ = proxy.send_event(UserEvent::FixDone { outcome, auto, generation });
        });
        if spawned.is_err() {
            self.busy = false;
        }
    }

    fn on_fix_done(&mut self, outcome: Outcome, auto: bool, generation: u64) {
        self.busy = false;
        match outcome {
            Outcome::Buffer(run) => {
                {
                    let mut t = self.shared.typing();
                    if t.generation == generation {
                        t.buf.replace_tail(run.len, &run.converted);
                        self.last_fix = Some(LastFix { buffer_after: t.buf.text(), run: run.clone() });
                    } else {
                        // The user typed during the fix; we no longer know
                        // exactly what is on screen.
                        t.buf.clear();
                        self.last_fix = None;
                    }
                }
                self.switch_layout(run.to);
                if auto {
                    let title = format!("Fixed automatically · {} to undo", hotkeys::label(&self.cfg.hotkey));
                    self.show_popup(PopupKind::Info, &title, &run.converted, INFO_TTL);
                }
            }
            Outcome::Selection { to } => {
                self.last_fix = None;
                self.switch_layout(to);
            }
            Outcome::Nothing => {
                self.info("Nothing to fix", "Select text (or just type), then press the shortcut");
            }
        }
    }

    fn switch_layout(&mut self, to: Layout) {
        if !self.cfg.switch_layout {
            return;
        }
        if let Err(e) = platform::select_layout(to) {
            self.info("Couldn't switch keyboard", &e);
        }
    }

    // ----- menu & commands ---------------------------------------------------

    fn on_menu(&mut self, e: MenuEvent) {
        let id = e.id();
        let i = &self.items;
        if id == i.fix.id() {
            self.request_fix(true, EXTERNAL_TRIGGER_DELAY);
        } else if id == i.convert_clipboard.id() {
            self.on_command(Command::ConvertClipboard);
        } else if id == i.auto_detect.id() {
            self.set_auto_detect(i.auto_detect.is_checked());
        } else if id == i.auto_correct.id() {
            self.cfg.auto_correct = i.auto_correct.is_checked();
            self.save();
        } else if id == i.switch_layout.id() {
            self.cfg.switch_layout = i.switch_layout.is_checked();
            self.save();
        } else if id == i.login.id() {
            let want = i.login.is_checked();
            if let Err(err) = platform::set_login_item(want) {
                self.items.login.set_checked(!want);
                self.info("Couldn't change login item", &err);
            }
        } else if id == i.permissions.id() {
            platform::request_permissions();
            platform::open_permission_settings();
        } else if id == i.about.id() {
            let cfg = Config::path().map(|p| p.display().to_string()).unwrap_or_default();
            let langs: Vec<String> = self.cfg.profiles().pairs().map(|p| p.to_string()).collect();
            self.info(&format!("{APP_NAME} {} — {}", env!("CARGO_PKG_VERSION"), langs.join(", ")), &cfg);
        } else if id == i.quit.id() {
            self.hide_popup();
            std::process::exit(0);
        } else if let Some(idx) = i.hotkeys.iter().position(|h| h.id() == id) {
            self.choose_hotkey(idx);
        } else if let Some(idx) = i.languages.iter().position(|h| h.id() == id) {
            self.toggle_pair(idx);
        }
    }

    fn on_command(&mut self, c: Command) {
        match c {
            Command::Fix => self.request_fix(false, EXTERNAL_TRIGGER_DELAY),
            Command::FixSelection => self.request_fix(true, EXTERNAL_TRIGGER_DELAY),
            Command::ConvertClipboard => match fixer::convert_clipboard(self.cfg.profiles()) {
                Some(to) => self.info("Clipboard converted", &format!("Now in {to} — paste it")),
                None => self.info("Nothing to convert", "The clipboard has no text in your enabled languages"),
            },
            Command::AutoDetectOn => self.set_auto_detect(true),
            Command::AutoDetectOff => self.set_auto_detect(false),
            Command::AutoDetectToggle => self.set_auto_detect(!self.cfg.auto_detect),
        }
    }

    fn set_auto_detect(&mut self, on: bool) {
        self.cfg.auto_detect = on;
        self.items.auto_detect.set_checked(on);
        if !on && self.popup_kind == Some(PopupKind::Suggestion) {
            self.hide_popup();
        }
        self.save();
        self.refresh_status();
    }

    fn toggle_pair(&mut self, idx: usize) {
        let pair = Pair::ALL[idx];
        let mut profiles = self.cfg.profiles();
        profiles.set(pair, self.items.languages[idx].is_checked());
        if profiles.is_empty() {
            self.items.languages[idx].set_checked(true);
            self.info("Keep at least one", "At least one language pair has to stay on");
            return;
        }
        self.cfg.set_profiles(profiles);
        self.save();
        self.hide_popup();
    }

    fn choose_hotkey(&mut self, idx: usize) {
        let preset = &hotkeys::PRESETS[idx];
        let previous = self.cfg.hotkey.clone();
        if self.register_hotkey(preset.spec) {
            self.cfg.hotkey = preset.spec.to_string();
            self.save();
        } else {
            self.register_hotkey(&previous);
            self.info("Shortcut unavailable", &format!("{} is used by another app", preset.label));
        }
        for (k, item) in self.items.hotkeys.iter().enumerate() {
            item.set_checked(hotkeys::PRESETS[k].spec.eq_ignore_ascii_case(&self.cfg.hotkey));
        }
        self.items.fix.set_text(fix_label(&self.cfg.hotkey));
    }

    fn register_hotkey(&mut self, spec: &str) -> bool {
        let Some(mgr) = &self.hotkey_manager else {
            return false;
        };
        if let Some(old) = self.hotkey.take() {
            let _ = mgr.unregister(old);
        }
        match HotKey::from_str(spec) {
            Ok(hk) if mgr.register(hk).is_ok() => {
                self.hotkey = Some(hk);
                true
            }
            _ => false,
        }
    }

    fn refresh_status(&mut self) {
        let perms_ok = self.monitor_active && platform::can_inject();
        let text = if !perms_ok {
            "⚠︎ Needs permissions — see below"
        } else if self.cfg.auto_detect {
            "● Watching for wrong layout"
        } else {
            "○ Detection paused (shortcut still works)"
        };
        self.items.status.set_text(text);
        self.items.permissions.set_enabled(!perms_ok);
    }

    fn save(&self) {
        if let Err(e) = self.cfg.save() {
            eprintln!("{APP_NAME}: could not save settings: {e}");
        }
    }

    // ----- popup -------------------------------------------------------------

    fn show_popup(&mut self, kind: PopupKind, title: &str, body: &str, ttl: Duration) {
        let preview = preview(body);
        let rtl = dominant_layout(&preview) == Some(Layout::Hebrew);
        let anchor = platform::caret_rect();
        self.popup.show(title, &preview, rtl, anchor);
        self.popup_kind = Some(kind);
        self.popup_deadline = Some(Instant::now() + ttl);
    }

    fn info(&mut self, title: &str, body: &str) {
        self.show_popup(PopupKind::Info, title, body, INFO_TTL);
    }

    fn hide_popup(&mut self) {
        if self.popup_kind.take().is_some() {
            self.popup.hide();
        }
        self.popup_deadline = None;
    }
}

fn fix_label(spec: &str) -> String {
    format!("Fix Selected Text   ({} fixes last typed)", hotkeys::label(spec))
}

/// One line, at most PREVIEW_MAX_CHARS, keeping the *end* (most recent text).
fn preview(text: &str) -> String {
    let one_line: String = text.trim().chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let n = one_line.chars().count();
    if n <= PREVIEW_MAX_CHARS {
        one_line
    } else {
        let tail: String = one_line.chars().skip(n - PREVIEW_MAX_CHARS + 1).collect();
        format!("…{tail}")
    }
}

#[cfg(test)]
mod tests {
    use super::preview;

    #[test]
    fn preview_keeps_tail() {
        assert_eq!(preview("  abc \n"), "abc");
        let long = "x".repeat(100) + "END";
        let p = preview(&long);
        assert!(p.ends_with("END"));
        assert_eq!(p.chars().count(), super::PREVIEW_MAX_CHARS);
    }
}
