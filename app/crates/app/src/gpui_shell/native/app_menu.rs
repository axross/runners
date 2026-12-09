use std::sync::Arc;

use gpui_kit::base::input;
use gpui_kit::{App, KeyBinding, Menu, MenuItem, OsAction};
use marshal_tray::menu_id;
use marshal_view::{Action, Menu as ViewMenu};
use objc2::MainThreadMarker;
use objc2_app_kit::NSApplication;

use super::{Bridge, Effect};

gpui_kit::actions!(
    marshal,
    [
        About, Hide, HideOthers, ShowAll, Quit, StartAll, StopAll, BuildImage, Minimize, Close
    ]
);

fn route<A: gpui_kit::Action>(cx: &mut App, bridge: &Arc<Bridge>, action: Action) {
    let Some(id) = menu_id(&action) else { return };
    let bridge = Arc::clone(bridge);
    cx.on_action(move |_: &A, _| bridge.send(Effect::Menu(id.to_owned())));
}

pub(super) fn install(bridge: Arc<Bridge>, cx: &mut App) {
    route::<Quit>(cx, &bridge, Action::Quit);
    route::<StartAll>(cx, &bridge, Action::StartAll);
    route::<StopAll>(cx, &bridge, Action::StopAll);
    route::<BuildImage>(cx, &bridge, Action::BuildImage);
    cx.on_action(|_: &About, _| {
        if let Some(main) = MainThreadMarker::new() {
            NSApplication::sharedApplication(main).orderFrontStandardAboutPanel(None);
        }
    })
    .on_action(|_: &Hide, cx| cx.hide())
    .on_action(|_: &HideOthers, cx| cx.hide_other_apps())
    .on_action(|_: &ShowAll, cx| cx.unhide_other_apps())
    .on_action(|_: &Minimize, cx| {
        if let Some(active) = cx.active_window() {
            cx.defer(move |cx| {
                let _ = active.update(cx, |_, window, _| window.minimize_window());
            });
        }
    })
    .on_action(|_: &Close, cx| {
        if let Some(active) = cx.active_window() {
            cx.defer(move |cx| {
                let _ = active.update(cx, |_, window, _| window.remove_window());
            });
        }
    });
    cx.bind_keys([
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-h", Hide, None),
        KeyBinding::new("alt-cmd-h", HideOthers, None),
        KeyBinding::new("cmd-m", Minimize, None),
        KeyBinding::new("cmd-w", Close, None),
    ]);
    set(None, cx);
}

fn item(
    view: Option<&ViewMenu>,
    action: Action,
    fallback: &'static str,
    command: impl gpui_kit::Action,
) -> MenuItem {
    let row = view.and_then(|menu| menu.items.iter().find(|item| item.action == action));
    let label = row.map_or(fallback, |item| item.label.as_str()).to_owned();
    if row.is_some_and(|item| item.available) {
        MenuItem::action(label, command)
    } else {
        // AppKit revalidates on menu open. A registered global command would
        // validate as enabled even when the session disabled the row.
        MenuItem::action(label, gpui_kit::NoAction).disabled(true)
    }
}

pub(super) fn set(view: Option<&ViewMenu>, cx: &App) {
    let [_, start, stop, build, quit] = marshal_view::HOST.menu;
    cx.set_menus([
        Menu::new("Marshal").items([
            MenuItem::action("About Marshal", About),
            MenuItem::separator(),
            MenuItem::action("Hide Marshal", Hide),
            MenuItem::action("Hide Others", HideOthers),
            MenuItem::action("Show All", ShowAll),
            MenuItem::separator(),
            item(view, Action::Quit, quit, Quit),
        ]),
        Menu::new("Edit").items([
            MenuItem::os_action("Undo", input::Undo, OsAction::Undo),
            MenuItem::os_action("Redo", input::Redo, OsAction::Redo),
            MenuItem::separator(),
            MenuItem::os_action("Cut", input::Cut, OsAction::Cut),
            MenuItem::os_action("Copy", input::Copy, OsAction::Copy),
            MenuItem::os_action("Paste", input::Paste, OsAction::Paste),
            MenuItem::os_action("Select All", input::SelectAll, OsAction::SelectAll),
        ]),
        Menu::new("Runners").items([
            item(view, Action::StartAll, start, StartAll),
            item(view, Action::StopAll, stop, StopAll),
            item(view, Action::BuildImage, build, BuildImage),
        ]),
        Menu::new("Window").items([
            MenuItem::action("Minimize", Minimize),
            MenuItem::action("Close", Close),
        ]),
    ]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runner_command_tracks_latest_availability_and_label() {
        assert!(item(None, Action::StopAll, "Stop", StopAll).is_disabled());
        let mut menu = ViewMenu {
            summary: String::new(),
            items: vec![marshal_view::MenuItem {
                action: Action::StopAll,
                label: "Stop All Runners".into(),
                available: false,
                reason: None,
                confirmation: None,
            }],
        };
        assert!(matches!(
            item(Some(&menu), Action::StopAll, "Stop", StopAll),
            MenuItem::Action { action, disabled: true, .. } if action.as_any().is::<gpui_kit::NoAction>()
        ));
        for row in &mut menu.items {
            row.available = true;
        }
        assert!(
            matches!(item(Some(&menu), Action::StopAll, "Stop", StopAll),
                MenuItem::Action { name, disabled: false, .. } if name == "Stop All Runners"
            )
        );
    }
}
