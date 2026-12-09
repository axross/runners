#[cfg(target_os = "macos")]
mod app_menu;

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::{App, Task};
use marshal_tray::{Look, Surface, Watch, bitmap, menu_id, taskbar_reading};
use marshal_view::{Menu, View};
use muda::{MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

use super::bridge::{Bridge, Effect};

pub(super) struct Tray {
    icon: TrayIcon,
    watch: Rc<RefCell<Watch>>,
    surface: Surface,
    _poll: Task<()>,
}

impl Tray {
    pub(super) fn new(
        bridge: Arc<Bridge>,
        cx: &mut App,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let mut watch = Watch::new();
        let polled = watch.poll(taskbar_reading(), primary_scale());
        if let Some(warn) = polled.warn {
            eprintln!("{warn}");
        }
        let icon = TrayIconBuilder::new()
            .with_id("marshal")
            .with_icon(image(watch.current())?)
            .with_icon_as_template(cfg!(target_os = "macos"))
            .with_menu_on_left_click(cfg!(target_os = "macos"))
            .build()?;

        #[cfg(target_os = "macos")]
        app_menu::install(Arc::clone(&bridge), cx);
        #[cfg(windows)]
        {
            use tray_icon::{MouseButton, MouseButtonState, TrayIconEvent};
            let bridge = Arc::clone(&bridge);
            TrayIconEvent::set_event_handler(Some(move |event| {
                if matches!(
                    event,
                    TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    }
                ) {
                    bridge.send(Effect::Show);
                }
            }));
        }
        #[cfg(target_os = "macos")]
        // A menu-bar click belongs to the system. Consume other icon events so
        // the default unbounded event receiver does not retain them.
        tray_icon::TrayIconEvent::set_event_handler(Some(|_| {}));
        MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
            bridge.send(Effect::Menu(event.id.0));
        }));

        let watch = Rc::new(RefCell::new(watch));
        let _poll = cx.spawn({
            let watch = Rc::clone(&watch);
            let icon = icon.clone();
            async move |cx| loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let reading = cx
                    .background_executor()
                    .spawn(async { taskbar_reading() })
                    .await;
                let polled = watch.borrow_mut().poll(reading, primary_scale());
                if let Some(warn) = polled.warn {
                    eprintln!("{warn}");
                }
                replace(&icon, polled.replace);
            }
        });
        Ok(Self {
            icon,
            watch,
            surface: Surface::new(),
            _poll,
        })
    }

    pub(super) fn show(&mut self, view: &View, _cx: &mut App) {
        replace(&self.icon, self.watch.borrow_mut().set_state(view.icon));
        let changes = self.surface.show(&view.menu, &view.tooltip);
        if let Some(menu) = changes.menu {
            #[cfg(target_os = "macos")]
            app_menu::set(Some(&menu), _cx);
            match build_menu(&menu) {
                Ok(menu) => self.icon.set_menu(Some(Box::new(menu))),
                Err(error) => eprintln!("error: Marshal cannot set its tray menu: {error}"),
            }
        }
        if let Some(tooltip) = changes.tooltip
            && let Err(error) = self.icon.set_tooltip(Some(tooltip))
        {
            eprintln!("error: Marshal cannot set its tray tooltip: {error}");
        }
    }
}

fn image(look: Look) -> Result<Icon, tray_icon::BadIcon> {
    let pixels = bitmap(look.state, look.colour, look.size);
    Icon::from_rgba(pixels.rgba, pixels.size, pixels.size)
}

fn replace(icon: &TrayIcon, look: Option<Look>) {
    let Some(look) = look else { return };
    if let Err(error) = set_image(icon, look) {
        eprintln!("error: Marshal cannot replace its tray image: {error}");
    }
}

fn set_image(icon: &TrayIcon, look: Look) -> Result<(), Box<dyn std::error::Error>> {
    let image = Some(image(look)?);
    #[cfg(target_os = "macos")]
    icon.set_icon_with_as_template(image, true)?;
    #[cfg(windows)]
    icon.set_icon(image)?;
    Ok(())
}

fn build_menu(menu: &Menu) -> muda::Result<muda::Menu> {
    let built = muda::Menu::new();
    built.append(&MenuItem::new(&menu.summary, false, None))?;
    built.append(&PredefinedMenuItem::separator())?;
    for item in &menu.items {
        if let Some(id) = menu_id(&item.action) {
            built.append(&MenuItem::with_id(id, &item.label, item.available, None))?;
        }
    }
    Ok(built)
}

#[cfg(windows)]
fn primary_scale() -> Option<f64> {
    use winsafe::{AtomStr, HWND};
    let taskbar = HWND::FindWindow(Some(AtomStr::from_str("Shell_TrayWnd")), None).ok()??;
    let dpi = taskbar.GetDpiForWindow();
    (dpi > 0).then(|| f64::from(dpi) / 96.0)
}

#[cfg(target_os = "macos")]
fn primary_scale() -> Option<f64> {
    let screens = objc2_app_kit::NSScreen::screens(objc2::MainThreadMarker::new()?);
    Some(screens.firstObject()?.backingScaleFactor())
}
