use gpui_kit::base::input::{Input, InputAccessibility, InputEvent, InputState};
use gpui_kit::base::{A11yDisabledExt, ColorTokens, Tooltip};
use gpui_kit::prelude::*;
use gpui_kit::{App, Context, Div, Entity, Role, Subscription, Window, div};
use marshal_session::Handle;
use marshal_view::{Action, Control, TokenRow, View};

use super::Screen;

#[derive(Clone, PartialEq, Eq)]
enum Owner {
    Repository(String),
    Organization(String),
}

impl Owner {
    fn of(row: &TokenRow) -> Self {
        match &row.organization {
            Some(org) => Self::Organization(org.clone()),
            None => Self::Repository(row.repository.clone()),
        }
    }
}

fn pool_token(view: &View) -> Option<(&TokenRow, &Control)> {
    let list = view.list()?;
    let pool = list.pools.first()?;
    let row = if let Some(org) = &pool.organization {
        list.tokens
            .organizations
            .iter()
            .find(|row| row.organization.as_ref() == Some(org))
    } else {
        list.tokens
            .rows
            .iter()
            .find(|row| row.repository == pool.repository)
    }?;
    let control = row.controls.iter().find(|control| {
        matches!(
            control.action,
            Action::SetToken(_) | Action::ReplaceToken(_)
        )
    })?;
    Some((row, control))
}

pub(super) fn accessibility(label: String) -> InputAccessibility {
    InputAccessibility::new(Some(Role::PasswordInput))
        .with_label(Some(label.into()))
        .with_accessibility_id(Some("marshal-pool-token".into()))
        .with_value_exposed(false)
}

struct Field {
    owner: Owner,
    input: Entity<InputState>,
    _changes: Subscription,
}

#[derive(Default)]
pub(super) struct TokenEditor {
    field: Option<Field>,
    saving: bool,
    failed: Option<Owner>,
}

impl TokenEditor {
    pub(super) fn clear(&mut self) {
        self.field = None;
    }

    pub(super) fn clear_in(&mut self, window: &mut Window, cx: &mut App) {
        if let Some(field) = self.field.take() {
            field
                .input
                .update(cx, |input, cx| input.set_value("", window, cx));
        }
    }

    pub(super) fn reconcile(&mut self, view: &View) {
        if let Some(field) = &self.field
            && !pool_token(view)
                .is_some_and(|(row, control)| control.available && Owner::of(row) == field.owner)
        {
            self.clear();
        }
    }

    #[cfg(all(test, debug_assertions, target_os = "linux"))]
    pub(super) fn input(&self) -> Option<&Entity<InputState>> {
        self.field.as_ref().map(|field| &field.input)
    }

    pub(super) fn render(
        &mut self,
        view: Option<&View>,
        window: &mut Window,
        cx: &mut Context<Screen>,
    ) -> Option<Div> {
        let (row, control) = pool_token(view?)?;
        let owner = Owner::of(row);
        let label = format!(
            "Token for {}",
            row.organization.as_ref().unwrap_or(&row.repository)
        );
        let (_, colors) = super::panel(window);
        let mut section = div()
            .w_full()
            .flex()
            .flex_col()
            .gap_1()
            .child(label.clone())
            .child(row.status.clone().unwrap_or_else(|| row.state_text.clone()));
        if self.failed.as_ref() == Some(&owner) {
            section = section.child("The session could not answer the token request.");
        }
        let reason = if !control.available {
            control
                .reason
                .as_deref()
                .or(Some("Token storage is unavailable."))
        } else if self.saving {
            Some("Unavailable while the token is being saved.")
        } else {
            let field = self.field.get_or_insert_with(|| {
                let input = cx.new(|cx| {
                    let mut input = InputState::new(window, cx).masked(true);
                    input.set_accessibility(accessibility(label));
                    input
                });
                let changes = cx.subscribe(&input, |_, _, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::Change) {
                        cx.notify();
                    }
                });
                Field {
                    owner: owner.clone(),
                    input,
                    _changes: changes,
                }
            });
            section = section.child(
                div()
                    .w_full()
                    .border_1()
                    .border_color(colors.border)
                    .p_1()
                    .child(Input::new(&field.input)),
            );
            (field.input.read(cx).text().len() == 0).then_some("Unavailable: the field is empty.")
        };
        if let Some(reason) = reason {
            return Some(section.child(unavailable(
                "token-save",
                "Save token",
                reason,
                &colors,
                window,
                cx,
            )));
        }
        let id = self.field.as_ref()?.input.entity_id();
        Some(section.child(
            super::button("token-save", "Save token".into(), &colors).on_click(cx.listener(
                move |screen, _, window, cx| {
                    if screen.visible
                        && screen
                            .token
                            .field
                            .as_ref()
                            .is_some_and(|f| f.input.entity_id() == id)
                    {
                        screen
                            .token
                            .submit(screen.view.as_deref(), &screen.handle, window, cx);
                    }
                },
            )),
        ))
    }

    pub(super) fn submit(
        &mut self,
        view: Option<&View>,
        handle: &Handle,
        window: &mut Window,
        cx: &mut Context<Screen>,
    ) {
        let Some((row, control)) = view.and_then(pool_token) else {
            return;
        };
        let Some(field) = &self.field else { return };
        let owner = Owner::of(row);
        if self.saving
            || !control.available
            || field.owner != owner
            || field.input.read(cx).text().len() == 0
        {
            return;
        }
        let secret = field.input.update(cx, |input, cx| {
            let value = input.text().to_string();
            input.set_value("", window, cx);
            value
        });
        self.saving = true;
        self.failed = None;
        self.clear();
        cx.notify();
        let handle = handle.clone();
        cx.spawn(async move |screen, cx| {
            let result = match &owner {
                Owner::Organization(org) => {
                    handle.set_organization_token(org.clone(), secret).await
                }
                Owner::Repository(repo) => handle.set_token(repo.clone(), secret).await,
            };
            let _ = screen.update(cx, |screen, cx| {
                screen.token.saving = false;
                screen.token.failed = result.is_err().then_some(owner);
                cx.notify();
            });
        })
        .detach();
    }
}

pub(super) fn unavailable(
    id: &'static str,
    label: &str,
    reason: &str,
    colors: &ColorTokens,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    div()
        .flex()
        .flex_col()
        .items_start()
        .gap_1()
        .child(unavailable_button(id, label, reason, colors, window, cx))
        .child(reason.to_owned())
}

pub(super) fn unavailable_button(
    id: &'static str,
    label: &str,
    reason: &str,
    colors: &ColorTokens,
    window: &mut Window,
    cx: &mut App,
) -> impl gpui_kit::Element + use<> {
    let focus = window
        .use_keyed_state(id, cx, |_, cx| cx.focus_handle())
        .read(cx)
        .clone();
    let popup = reason.to_owned();
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label.to_owned())
        .aria_description(reason.to_owned())
        .track_focus(&focus.tab_stop(true))
        .px_3()
        .py_1()
        .rounded_md()
        .border_1()
        .border_color(colors.border)
        .focus_visible(|style| style.border_color(colors.ring))
        .tooltip(move |_, cx| cx.new(|_| Reason(popup.clone())).into())
        .child(label.to_owned())
        .a11y_disabled(true)
}

struct Reason(String);

impl Render for Reason {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let (_, colors) = super::panel(window);
        Tooltip::new("unavailable-reason")
            .bg(colors.background)
            .text_color(colors.foreground)
            .border_1()
            .border_color(colors.border)
            .p_2()
            .child(self.0.clone())
    }
}
