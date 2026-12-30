//! Native KDE Plasma / Freedesktop `StatusNotifierItem` + `com.canonical.dbusmenu`
//! system tray icon using pure-Rust `zbus` (no C `libdbus` dependency).

use std::sync::mpsc::Sender;

use ohv_ui_app::DesktopCommand;

#[cfg(target_os = "linux")]
mod imp {
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::mpsc::{self, Sender};
    use std::sync::{Arc, Mutex};
    use std::thread;

    use ohv_ui_app::DesktopCommand;
    use zbus::blocking::connection::Builder;
    use zbus::interface;
    use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Str, Value};

    const MENU_TOGGLE: i32 = 1;
    const MENU_SHOW: i32 = 2;
    const MENU_SEP: i32 = 3;
    const MENU_QUIT: i32 = 4;

    #[derive(Clone)]
    struct SharedTrayState {
        status_tooltip: Arc<Mutex<String>>,
        recording: Arc<Mutex<bool>>,
        menu_revision: Arc<AtomicU32>,
    }

    struct StatusNotifierItem {
        cmd_tx: Sender<DesktopCommand>,
        state: SharedTrayState,
    }

    #[interface(name = "org.kde.StatusNotifierItem")]
    impl StatusNotifierItem {
        #[zbus(property)]
        fn category(&self) -> &'static str {
            "ApplicationStatus"
        }

        #[zbus(property)]
        fn id(&self) -> &'static str {
            "openhinovoice"
        }

        #[zbus(property)]
        fn title(&self) -> &'static str {
            "OpenHinoVoice"
        }

        #[zbus(property)]
        fn status(&self) -> &'static str {
            "Active"
        }

        #[zbus(property)]
        fn window_id(&self) -> i32 {
            0
        }

        #[zbus(property)]
        fn icon_name(&self) -> &'static str {
            "openhinovoice"
        }

        #[zbus(property)]
        fn icon_theme_path(&self) -> String {
            dirs::data_local_dir()
                .map(|d| d.join("icons").to_string_lossy().to_string())
                .unwrap_or_default()
        }

        #[zbus(property)]
        fn item_is_menu(&self) -> bool {
            false
        }

        #[zbus(property)]
        fn menu(&self) -> OwnedObjectPath {
            ObjectPath::from_static_str_unchecked("/MenuBar").into()
        }

        #[zbus(property)]
        fn tool_tip(&self) -> (String, Vec<(i32, i32, Vec<u8>)>, String, String) {
            let desc = self
                .state
                .status_tooltip
                .lock()
                .map(|g| g.clone())
                .unwrap_or_else(|_| "待機中".to_string());
            (
                "openhinovoice".to_string(),
                Vec::new(),
                "OpenHinoVoice".to_string(),
                desc,
            )
        }

        fn activate(&self, _x: i32, _y: i32) {
            let _ = self.cmd_tx.send(DesktopCommand::ShowMainWindow);
        }

        fn secondary_activate(&self, _x: i32, _y: i32) {
            let _ = self.cmd_tx.send(DesktopCommand::ToggleRecording);
        }

        fn context_menu(&self, _x: i32, _y: i32) {
            let _ = self.cmd_tx.send(DesktopCommand::ShowMainWindow);
        }

        fn scroll(&self, _delta: i32, _orientation: &str) {}
    }

    struct TrayMenu {
        cmd_tx: Sender<DesktopCommand>,
        state: SharedTrayState,
    }

    type MenuProps = HashMap<String, OwnedValue>;
    type MenuItem = (i32, MenuProps, Vec<OwnedValue>);

    pub(super) fn prop_str(val: &str) -> OwnedValue {
        OwnedValue::from(Str::from(val.to_owned()))
    }

    pub(super) fn prop_bool(val: bool) -> OwnedValue {
        OwnedValue::from(val)
    }

    pub(super) fn make_item(id: i32, label: &str) -> Option<OwnedValue> {
        let mut props: MenuProps = HashMap::new();
        props.insert("label".to_string(), prop_str(label));
        props.insert("enabled".to_string(), prop_bool(true));
        props.insert("visible".to_string(), prop_bool(true));
        let tuple: (i32, MenuProps, Vec<OwnedValue>) = (id, props, Vec::new());
        Value::from(tuple).try_to_owned().ok()
    }

    pub(super) fn make_sep(id: i32) -> Option<OwnedValue> {
        let mut props: MenuProps = HashMap::new();
        props.insert("type".to_string(), prop_str("separator"));
        props.insert("visible".to_string(), prop_bool(true));
        let tuple: (i32, MenuProps, Vec<OwnedValue>) = (id, props, Vec::new());
        Value::from(tuple).try_to_owned().ok()
    }

    #[interface(name = "com.canonical.dbusmenu")]
    impl TrayMenu {
        #[zbus(property)]
        fn version(&self) -> u32 {
            3
        }

        #[zbus(property)]
        fn status(&self) -> &'static str {
            "normal"
        }

        fn get_layout(
            &self,
            _parent_id: i32,
            _recursion_depth: i32,
            _property_names: Vec<String>,
        ) -> (u32, MenuItem) {
            let is_rec = self.state.recording.lock().map(|g| *g).unwrap_or(false);
            let rev = self.state.menu_revision.load(Ordering::Relaxed);
            let toggle_label = if is_rec {
                "録音を確定して文字起こし"
            } else {
                "音声入力を開始"
            };
            let mut root_props: MenuProps = HashMap::new();
            root_props.insert("children-display".to_string(), prop_str("submenu"));
            let children: Vec<OwnedValue> = [
                make_item(MENU_TOGGLE, toggle_label),
                make_item(MENU_SHOW, "OpenHinoVoice を開く"),
                make_sep(MENU_SEP),
                make_item(MENU_QUIT, "終了"),
            ]
            .into_iter()
            .flatten()
            .collect();
            (rev, (0, root_props, children))
        }

        fn get_group_properties(
            &self,
            _ids: Vec<i32>,
            _property_names: Vec<String>,
        ) -> Vec<(i32, MenuProps)> {
            Vec::new()
        }

        fn event(&self, id: i32, event_id: &str, _data: Value<'_>, _timestamp: u32) {
            if event_id != "clicked" {
                return;
            }
            match id {
                MENU_TOGGLE => {
                    let _ = self.cmd_tx.send(DesktopCommand::ToggleRecording);
                }
                MENU_SHOW => {
                    let _ = self.cmd_tx.send(DesktopCommand::ShowMainWindow);
                }
                MENU_QUIT => {
                    let _ = self.cmd_tx.send(DesktopCommand::QuitApp);
                }
                _ => {}
            }
        }

        fn about_to_show(&self, _id: i32) -> bool {
            false
        }
    }

    pub struct TrayHandle {
        state: SharedTrayState,
        notify_tx: Option<Sender<u32>>,
        active: bool,
    }

    impl TrayHandle {
        pub fn start(cmd_tx: Sender<DesktopCommand>, initial_hotkey: &str) -> Self {
            let state = SharedTrayState {
                status_tooltip: Arc::new(Mutex::new(format!("待機中 · キー {initial_hotkey}"))),
                recording: Arc::new(Mutex::new(false)),
                menu_revision: Arc::new(AtomicU32::new(1)),
            };

            let (ready_tx, ready_rx) = mpsc::channel::<bool>();
            let (notify_tx, notify_rx) = mpsc::channel::<u32>();
            let state_bg = state.clone();

            let spawn_ok = thread::Builder::new()
                .name("ohv-tray".to_string())
                .spawn(move || {
                    let sni = StatusNotifierItem {
                        cmd_tx: cmd_tx.clone(),
                        state: state_bg.clone(),
                    };
                    let menu = TrayMenu {
                        cmd_tx,
                        state: state_bg,
                    };

                    let conn_res = Builder::session()
                        .and_then(|b| b.serve_at("/StatusNotifierItem", sni))
                        .and_then(|b| b.serve_at("/MenuBar", menu))
                        .and_then(|b| b.build());

                    let Ok(conn) = conn_res else {
                        let _ = ready_tx.send(false);
                        return;
                    };

                    let unique_name = conn
                        .unique_name()
                        .map(|n| n.as_str().to_string())
                        .unwrap_or_default();

                    let registered = conn
                        .call_method(
                            Some("org.kde.StatusNotifierWatcher"),
                            "/StatusNotifierWatcher",
                            Some("org.kde.StatusNotifierWatcher"),
                            "RegisterStatusNotifierItem",
                            &(unique_name.as_str(),),
                        )
                        .is_ok();

                    let _ = ready_tx.send(registered);
                    if !registered {
                        return;
                    }

                    // Keep the D-Bus connection alive and emit change signals on status updates.
                    for rev in notify_rx {
                        let _ = conn.emit_signal(
                            None::<&str>,
                            "/StatusNotifierItem",
                            "org.kde.StatusNotifierItem",
                            "NewToolTip",
                            &(),
                        );
                        let _ = conn.emit_signal(
                            None::<&str>,
                            "/StatusNotifierItem",
                            "org.kde.StatusNotifierItem",
                            "NewStatus",
                            &("Active",),
                        );
                        let _ = conn.emit_signal(
                            None::<&str>,
                            "/MenuBar",
                            "com.canonical.dbusmenu",
                            "LayoutUpdated",
                            &(rev, 0i32),
                        );
                    }
                })
                .is_ok();

            let active = spawn_ok
                && ready_rx
                    .recv_timeout(std::time::Duration::from_secs(2))
                    .unwrap_or(false);
            if active {
                eprintln!("[ohv-tray] StatusNotifierItem registered");
            }
            Self {
                state,
                notify_tx: if active { Some(notify_tx) } else { None },
                active,
            }
        }

        pub fn is_active(&self) -> bool {
            self.active
        }

        pub fn set_status(&self, tooltip: &str, is_recording: bool) {
            if let Ok(mut g) = self.state.status_tooltip.lock() {
                *g = tooltip.to_string();
            }
            if let Ok(mut g) = self.state.recording.lock() {
                *g = is_recording;
            }
            let rev = self.state.menu_revision.fetch_add(1, Ordering::Relaxed) + 1;
            if let Some(ref tx) = self.notify_tx {
                let _ = tx.send(rev);
            }
        }

        pub fn sync_main_thread(&self) {}
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use std::cell::RefCell;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::Sender;
    use std::sync::{Arc, Mutex};

    use ohv_ui_app::DesktopCommand;
    use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

    const ICON_SIZE: usize = 32;

    struct DesiredTrayState {
        tooltip: String,
        is_recording: bool,
    }

    struct MacTrayObjects {
        tray_icon: TrayIcon,
        toggle_item: MenuItem,
    }

    thread_local! {
        static MAC_TRAY: RefCell<Option<MacTrayObjects>> = const { RefCell::new(None) };
    }

    /// Generates a 32x32 RGBA icon for the macOS menu bar:
    /// - idle: monochrome ring + center dot (template image adapts to light/dark bar)
    /// - recording: solid vermilion-red dot
    pub(super) fn build_tray_icon_rgba(is_recording: bool) -> Vec<u8> {
        let mut rgba = vec![0u8; ICON_SIZE * ICON_SIZE * 4];
        let center = (ICON_SIZE as f32 - 1.0) / 2.0;

        for y in 0..ICON_SIZE {
            for x in 0..ICON_SIZE {
                let dx = x as f32 - center;
                let dy = y as f32 - center;
                let dist = (dx * dx + dy * dy).sqrt();
                let idx = (y * ICON_SIZE + x) * 4;

                let alpha = if is_recording {
                    if dist <= 10.5 {
                        1.0
                    } else if dist <= 11.5 {
                        11.5 - dist
                    } else {
                        0.0
                    }
                } else {
                    let ring = if (8.5..=11.5).contains(&dist) {
                        1.0
                    } else if (7.5..8.5).contains(&dist) {
                        dist - 7.5
                    } else if (11.5..=12.5).contains(&dist) {
                        12.5 - dist
                    } else {
                        0.0
                    };
                    let dot = if dist <= 4.2 {
                        1.0
                    } else if dist <= 5.2 {
                        5.2 - dist
                    } else {
                        0.0
                    };
                    ring.max(dot)
                };

                if alpha > 0.0 {
                    let a = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
                    if is_recording {
                        rgba[idx] = 229;
                        rgba[idx + 1] = 57;
                        rgba[idx + 2] = 53;
                        rgba[idx + 3] = a;
                    } else {
                        rgba[idx] = 0;
                        rgba[idx + 1] = 0;
                        rgba[idx + 2] = 0;
                        rgba[idx + 3] = a;
                    }
                }
            }
        }
        rgba
    }

    fn build_icon(is_recording: bool) -> Result<Icon, String> {
        let rgba = build_tray_icon_rgba(is_recording);
        Icon::from_rgba(rgba, ICON_SIZE as u32, ICON_SIZE as u32)
            .map_err(|e| format!("failed to build macOS tray icon: {e}"))
    }

    pub struct TrayHandle {
        state: Arc<Mutex<DesiredTrayState>>,
        dirty: Arc<AtomicBool>,
        active: bool,
    }

    impl TrayHandle {
        pub fn start(cmd_tx: Sender<DesktopCommand>, initial_hotkey: &str) -> Self {
            let initial_tooltip = format!("待機中 · キー {initial_hotkey}");
            let state = Arc::new(Mutex::new(DesiredTrayState {
                tooltip: initial_tooltip.clone(),
                is_recording: false,
            }));
            let dirty = Arc::new(AtomicBool::new(false));

            let menu = Menu::new();
            let toggle_item = MenuItem::new("音声入力を開始", true, None);
            let show_item = MenuItem::new("OpenHinoVoice を開く", true, None);
            let separator = PredefinedMenuItem::separator();
            let quit_item = MenuItem::new("終了", true, None);

            let toggle_id = toggle_item.id().clone();
            let show_id = show_item.id().clone();
            let quit_id = quit_item.id().clone();

            if menu.append(&toggle_item).is_err()
                || menu.append(&show_item).is_err()
                || menu.append(&separator).is_err()
                || menu.append(&quit_item).is_err()
            {
                eprintln!("[ohv-tray] failed to populate macOS menu bar menu");
                return Self {
                    state,
                    dirty,
                    active: false,
                };
            }

            let Ok(idle_icon) = build_icon(false) else {
                eprintln!("[ohv-tray] failed to construct macOS tray icon");
                return Self {
                    state,
                    dirty,
                    active: false,
                };
            };

            let tx_mutex = Mutex::new(cmd_tx);
            MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
                let cmd = if event.id == toggle_id {
                    Some(DesktopCommand::ToggleRecording)
                } else if event.id == show_id {
                    Some(DesktopCommand::ShowMainWindow)
                } else if event.id == quit_id {
                    Some(DesktopCommand::QuitApp)
                } else {
                    None
                };
                if let Some(cmd) = cmd {
                    if let Ok(tx) = tx_mutex.lock() {
                        let _ = tx.send(cmd);
                    }
                }
            }));

            let tray_icon = match TrayIconBuilder::new()
                .with_menu(Box::new(menu))
                .with_tooltip(&initial_tooltip)
                .with_icon(idle_icon)
                .with_icon_as_template(true)
                .build()
            {
                Ok(t) => t,
                Err(err) => {
                    eprintln!("[ohv-tray] macOS menu bar item unavailable: {err}");
                    return Self {
                        state,
                        dirty,
                        active: false,
                    };
                }
            };

            MAC_TRAY.with(|slot| {
                *slot.borrow_mut() = Some(MacTrayObjects {
                    tray_icon,
                    toggle_item,
                });
            });
            eprintln!("[ohv-tray] macOS menu bar item registered");

            Self {
                state,
                dirty,
                active: true,
            }
        }

        pub fn is_active(&self) -> bool {
            self.active
        }

        pub fn set_status(&self, tooltip: &str, is_recording: bool) {
            if let Ok(mut g) = self.state.lock() {
                g.tooltip = tooltip.to_string();
                g.is_recording = is_recording;
            }
            self.dirty.store(true, Ordering::Release);
        }

        pub fn sync_main_thread(&self) {
            if !self.active || !self.dirty.swap(false, Ordering::AcqRel) {
                return;
            }
            let snapshot = self
                .state
                .lock()
                .ok()
                .map(|g| (g.tooltip.clone(), g.is_recording));
            let Some((tooltip, is_recording)) = snapshot else {
                return;
            };
            MAC_TRAY.with(|slot| {
                if let Some(ref objs) = *slot.borrow() {
                    let _ = objs.tray_icon.set_tooltip(Some(tooltip));
                    let label = if is_recording {
                        "録音を確定して文字起こし"
                    } else {
                        "音声入力を開始"
                    };
                    objs.toggle_item.set_text(label);
                    if let Ok(icon) = build_icon(is_recording) {
                        let _ = objs.tray_icon.set_icon(Some(icon));
                        objs.tray_icon.set_icon_as_template(!is_recording);
                    }
                }
            });
        }
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
mod imp {
    use ohv_ui_app::DesktopCommand;
    use std::sync::mpsc::Sender;

    pub struct TrayHandle;

    impl TrayHandle {
        pub fn start(_cmd_tx: Sender<DesktopCommand>, _initial_hotkey: &str) -> Self {
            Self
        }

        pub fn is_active(&self) -> bool {
            false
        }

        pub fn set_status(&self, _tooltip: &str, _is_recording: bool) {}

        pub fn sync_main_thread(&self) {}
    }
}

pub use imp::TrayHandle;

pub fn start_tray(cmd_tx: Sender<DesktopCommand>, initial_hotkey: &str) -> TrayHandle {
    TrayHandle::start(cmd_tx, initial_hotkey)
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::imp::{make_item, make_sep, prop_bool, prop_str};

    #[test]
    fn dbusmenu_helpers_construct_values_without_panicking() {
        let _s = prop_str("音声入力を開始");
        let _b = prop_bool(true);
        assert!(make_item(1, "テスト").is_some());
        assert!(make_sep(3).is_some());
    }
}

#[cfg(all(test, target_os = "macos"))]
mod macos_tests {
    use super::imp::build_tray_icon_rgba;

    #[test]
    fn build_tray_icon_rgba_produces_valid_buffer() {
        for is_recording in [false, true] {
            let rgba = build_tray_icon_rgba(is_recording);
            assert_eq!(rgba.len(), 32 * 32 * 4);
            assert!(
                rgba.as_chunks::<4>().0.iter().any(|px| px[3] > 0),
                "expected non-transparent pixels for is_recording={is_recording}"
            );
        }
    }
}
