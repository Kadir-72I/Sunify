use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

pub const APP_ICON_ICO: &[u8] = include_bytes!("../assets/sunify.ico");

pub fn decode_app_icon_rgba() -> Option<(Vec<u8>, u32, u32)> {
    let img = image::load_from_memory(APP_ICON_ICO).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    Some((img.into_raw(), w, h))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    ShowMain,
    TogglePlay,
    Next,
    Prev,
    Quit,
}

pub struct SystemTray {
    #[allow(dead_code)]
    _tray: TrayIcon,
    show_id: MenuId,
    play_id: MenuId,
    next_id: MenuId,
    prev_id: MenuId,
    quit_id: MenuId,
}

impl SystemTray {
    pub fn new() -> Option<Self> {
        let (rgba, w, h) = decode_app_icon_rgba()?;
        let icon = Icon::from_rgba(rgba, w, h).ok()?;

        let menu = Menu::new();
        let show_item = MenuItem::new("Sunify'ı Göster", true, None);
        let play_item = MenuItem::new("Oynat / Duraklat", true, None);
        let next_item = MenuItem::new("Sonraki Şarkı", true, None);
        let prev_item = MenuItem::new("Önceki Şarkı", true, None);
        let quit_item = MenuItem::new("Çıkış", true, None);

        let show_id = show_item.id().clone();
        let play_id = play_item.id().clone();
        let next_id = next_item.id().clone();
        let prev_id = prev_item.id().clone();
        let quit_id = quit_item.id().clone();

        let _ = menu.append(&show_item);
        let _ = menu.append(&PredefinedMenuItem::separator());
        let _ = menu.append(&play_item);
        let _ = menu.append(&next_item);
        let _ = menu.append(&prev_item);
        let _ = menu.append(&PredefinedMenuItem::separator());
        let _ = menu.append(&quit_item);

        let tray = TrayIconBuilder::new()
            .with_tooltip("Sunify")
            .with_icon(icon)
            .with_menu(Box::new(menu))
            .build()
            .ok()?;

        Some(Self {
            _tray: tray,
            show_id,
            play_id,
            next_id,
            prev_id,
            quit_id,
        })
    }

    pub fn poll_actions(&self) -> Vec<TrayAction> {
        let mut actions = Vec::new();
        while let Ok(ev) = TrayIconEvent::receiver().try_recv() {
            match ev {
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
                | TrayIconEvent::DoubleClick {
                    button: MouseButton::Left,
                    ..
                } => {
                    actions.push(TrayAction::ShowMain);
                }
                _ => {}
            }
        }
        while let Ok(ev) = MenuEvent::receiver().try_recv() {
            if ev.id == self.show_id {
                actions.push(TrayAction::ShowMain);
            } else if ev.id == self.play_id {
                actions.push(TrayAction::TogglePlay);
            } else if ev.id == self.next_id {
                actions.push(TrayAction::Next);
            } else if ev.id == self.prev_id {
                actions.push(TrayAction::Prev);
            } else if ev.id == self.quit_id {
                actions.push(TrayAction::Quit);
            }
        }
        actions
    }
}
