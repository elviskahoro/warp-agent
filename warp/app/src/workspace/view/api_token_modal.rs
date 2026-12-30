//! Modal for connecting an AI provider API token (currently only
//! Vercel AI Gateway). Saving writes `~/.warp-embedded/llm-provider.env`,
//! which the embedded gateway's `llm_provider::resolve` reads as a fallback
//! under real env vars, and sets the vars on this process too.

use std::collections::HashMap;
use std::path::PathBuf;

use pathfinder_color::ColorU;
use pathfinder_geometry::vector::vec2f;
use warp_core::ui::appearance::Appearance;
use warp_core::ui::theme::Fill;
use warp_core::ui::theme::color::internal_colors;
use warpui::elements::{
    Align, Border, ChildAnchor, ChildView, ConstrainedBox, Container, CornerRadius,
    CrossAxisAlignment, DropShadow, Flex, MainAxisAlignment, MainAxisSize, MouseStateHandle,
    OffsetPositioning, ParentAnchor, ParentElement, ParentOffsetBounds, Radius, Shrinkable, Stack,
};
use warpui::fonts::Weight;
use warpui::platform::Cursor;
use warpui::ui_components::button::ButtonVariant;
use warpui::ui_components::components::{UiComponent, UiComponentStyles};
use warpui::{
    AppContext, Element, Entity, SingletonEntity, TypedActionView, View, ViewContext, ViewHandle,
};

use crate::editor::{
    EditorView, PropagateAndNoOpNavigationKeys, SingleLineEditorOptions, TextOptions,
};
use crate::view_components::{Dropdown, DropdownItem};

const MODAL_WIDTH: f32 = 440.;
const CORNER_RADIUS: f32 = 16.;
const PADDING: f32 = 24.;

pub const VERCEL_PROVIDER_ID: &str = "vercel";
pub const VERCEL_PROVIDER_LABEL: &str = "Vercel AI Gateway";

pub fn llm_provider_env_path() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(
        PathBuf::from(home)
            .join(".warp-embedded")
            .join("llm-provider.env"),
    )
}

pub fn read_saved_provider_env() -> HashMap<String, String> {
    let mut map = HashMap::new();
    let Some(path) = llm_provider_env_path() else {
        return map;
    };
    let Ok(contents) = std::fs::read_to_string(path) else {
        return map;
    };
    for line in contents.lines() {
        if let Some((k, v)) = line.split_once('=') {
            map.insert(k.trim().to_string(), v.trim().to_string());
        }
    }
    map
}

pub fn save_provider_token(provider: &str, token: &str) -> Result<PathBuf, String> {
    let token = token.trim();
    if token.is_empty() {
        return Err("API token is empty.".into());
    }
    let path = llm_provider_env_path().ok_or("HOME is not set.")?;
    let dir = path.parent().ok_or("Bad provider env path.")?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let key_env = match provider {
        VERCEL_PROVIDER_ID => "AI_GATEWAY_API_KEY",
        other => return Err(format!("Unsupported provider: {other}")),
    };
    let contents = format!("WARP_LLM_PROVIDER={provider}\n{key_env}={token}\n");
    std::fs::write(&path, contents).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    // SAFETY: best-effort mirror into this process; the env file above is
    // the durable store the gateway reads on restart.
    unsafe {
        std::env::set_var("WARP_LLM_PROVIDER", provider);
        std::env::set_var(key_env, token);
    }
    Ok(path)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApiTokenModalAction {
    SelectProvider(usize),
    SaveClicked,
    Close,
}

#[derive(Clone, Debug)]
pub enum ApiTokenModalEvent {
    Close,
    Saved,
}

#[derive(Default)]
struct StateHandles {
    close_button: MouseStateHandle,
    cancel_button: MouseStateHandle,
    save_button: MouseStateHandle,
}

pub struct ApiTokenModal {
    state_handles: StateHandles,
    token_editor: ViewHandle<EditorView>,
    provider_dropdown: ViewHandle<Dropdown<ApiTokenModalAction>>,
    selected_provider_index: usize,
    error: Option<String>,
    saved_message: Option<String>,
}

impl ApiTokenModal {
    pub fn new(ctx: &mut ViewContext<Self>) -> Self {
        let font_family = Appearance::as_ref(ctx).ui_font_family();
        let text_colors = crate::settings_view::editor_text_colors(Appearance::as_ref(ctx));
        let saved = read_saved_provider_env();
        let initial_token = std::env::var("AI_GATEWAY_API_KEY")
            .ok()
            .filter(|v| !v.is_empty())
            .or_else(|| saved.get("AI_GATEWAY_API_KEY").cloned())
            .unwrap_or_default();

        let token_editor = ctx.add_typed_action_view(move |ctx| {
            let options = SingleLineEditorOptions {
                is_password: true,
                text: TextOptions {
                    font_family_override: Some(font_family),
                    text_colors_override: Some(text_colors.clone()),
                    ..Default::default()
                },
                propagate_and_no_op_vertical_navigation_keys:
                    PropagateAndNoOpNavigationKeys::Always,
                ..Default::default()
            };
            let mut editor = EditorView::single_line(options, ctx);
            editor.set_placeholder_text("vck_...", ctx);
            if !initial_token.is_empty() {
                editor.set_buffer_text(&initial_token, ctx);
            }
            editor
        });

        let provider_dropdown = ctx.add_typed_action_view(|ctx| {
            let mut dropdown = Dropdown::new(ctx);
            dropdown.set_top_bar_max_width(320.);
            dropdown.set_menu_width(320., ctx);
            dropdown.set_items(
                vec![DropdownItem::new(
                    VERCEL_PROVIDER_LABEL.to_string(),
                    ApiTokenModalAction::SelectProvider(0),
                )],
                ctx,
            );
            dropdown.set_selected_by_index(0, ctx);
            dropdown
        });

        Self {
            state_handles: Default::default(),
            token_editor,
            provider_dropdown,
            selected_provider_index: 0,
            error: None,
            saved_message: None,
        }
    }

    fn token(&self, app: &AppContext) -> String {
        self.token_editor.as_ref(app).buffer_text(app)
    }

    fn label(
        appearance: &Appearance,
        text: &str,
        size: f32,
        weight: Option<Weight>,
    ) -> Box<dyn warpui::Element> {
        let theme = appearance.theme();
        let mut el = warpui::elements::FormattedTextElement::from_str(
            text.to_string(),
            appearance.ui_font_family(),
            size,
        )
        .with_color(internal_colors::text_main(
            theme,
            internal_colors::neutral_2(theme),
        ));
        if let Some(w) = weight {
            el = el.with_weight(w);
        }
        el.finish()
    }

    fn render_modal(&self, appearance: &Appearance) -> Box<dyn warpui::Element> {
        let theme = appearance.theme();
        let title = Self::label(
            appearance,
            "Connect an AI provider",
            16.,
            Some(Weight::Bold),
        );
        let description = Self::label(
            appearance,
            "Paste an API token for your provider. Agent conversations use it \
             via the embedded gateway — no Warp account sign-in needed.",
            13.,
            None,
        );
        let provider_label = Self::label(appearance, "Provider", 12., Some(Weight::Semibold));
        let token_label = Self::label(appearance, "API token", 12., Some(Weight::Semibold));
        let token_input = appearance
            .ui_builder()
            .text_input(self.token_editor.clone())
            .with_style(UiComponentStyles {
                width: Some(320.),
                ..Default::default()
            })
            .build()
            .finish();
        let dropdown = ChildView::new(&self.provider_dropdown).finish();

        let mut column = Flex::column()
            .with_main_axis_size(MainAxisSize::Min)
            .with_cross_axis_alignment(CrossAxisAlignment::Start)
            .with_child(Container::new(title).with_margin_bottom(8.).finish())
            .with_child(Container::new(description).with_margin_bottom(16.).finish())
            .with_child(
                Container::new(provider_label)
                    .with_margin_bottom(4.)
                    .finish(),
            )
            .with_child(Container::new(dropdown).with_margin_bottom(16.).finish())
            .with_child(Container::new(token_label).with_margin_bottom(4.).finish())
            .with_child(Container::new(token_input).with_margin_bottom(12.).finish());

        if let Some(error) = &self.error {
            column = column.with_child(
                Container::new(Self::label(appearance, error, 12., None))
                    .with_margin_bottom(12.)
                    .finish(),
            );
        }
        if let Some(msg) = &self.saved_message {
            column = column.with_child(
                Container::new(Self::label(appearance, msg, 12., None))
                    .with_margin_bottom(12.)
                    .finish(),
            );
        }

        let cancel = appearance
            .ui_builder()
            .button(
                ButtonVariant::Text,
                self.state_handles.cancel_button.clone(),
            )
            .with_text_label("Cancel".to_string())
            .build()
            .on_click(|ctx, _, _| ctx.dispatch_typed_action(ApiTokenModalAction::Close))
            .finish();
        let save_label = if self.saved_message.is_some() {
            "Saved"
        } else {
            "Save token"
        };
        let save = appearance
            .ui_builder()
            .button(
                ButtonVariant::Accent,
                self.state_handles.save_button.clone(),
            )
            .with_text_label(save_label.to_string())
            .build()
            .with_cursor(Cursor::PointingHand)
            .on_click(|ctx, _, _| ctx.dispatch_typed_action(ApiTokenModalAction::SaveClicked))
            .finish();
        let buttons = Flex::row()
            .with_main_axis_alignment(MainAxisAlignment::End)
            .with_child(Container::new(cancel).with_margin_right(8.).finish())
            .with_child(save)
            .finish();
        column = column.with_child(buttons);

        let close_button = appearance
            .ui_builder()
            .close_button(20., self.state_handles.close_button.clone())
            .with_style(UiComponentStyles {
                font_color: Some(ColorU::white()),
                ..Default::default()
            })
            .build()
            .on_click(|ctx, _, _| ctx.dispatch_typed_action(ApiTokenModalAction::Close))
            .finish();

        let card = Container::new(
            Shrinkable::new(
                1.,
                ConstrainedBox::new(column.finish())
                    .with_width(360.)
                    .finish(),
            )
            .finish(),
        )
        .with_background(internal_colors::neutral_1(theme))
        .with_corner_radius(CornerRadius::with_all(Radius::Pixels(CORNER_RADIUS)))
        .with_border(Border::all(1.).with_border_fill(theme.outline()))
        .with_drop_shadow(DropShadow::default())
        .with_uniform_padding(PADDING)
        .finish();
        let card = ConstrainedBox::new(card).with_width(MODAL_WIDTH).finish();

        let mut modal = Stack::new();
        modal.add_child(card);
        modal.add_positioned_child(
            close_button,
            OffsetPositioning::offset_from_parent(
                vec2f(-12., 12.),
                ParentOffsetBounds::ParentByPosition,
                ParentAnchor::TopRight,
                ChildAnchor::TopRight,
            ),
        );
        let mut stack = Stack::new();
        stack.add_positioned_child(
            modal.finish(),
            OffsetPositioning::offset_from_parent(
                vec2f(0., 0.),
                ParentOffsetBounds::WindowByPosition,
                ParentAnchor::Center,
                ChildAnchor::Center,
            ),
        );
        Container::new(Align::new(stack.finish()).finish())
            .with_background(Fill::Solid(ColorU::new(97, 97, 97, 255)).with_opacity(50))
            .finish()
    }
}

impl Entity for ApiTokenModal {
    type Event = ApiTokenModalEvent;
}

impl View for ApiTokenModal {
    fn ui_name() -> &'static str {
        "ApiTokenModal"
    }

    fn render(&self, app: &AppContext) -> Box<dyn warpui::Element> {
        self.render_modal(Appearance::as_ref(app))
    }

    fn on_focus(&mut self, _focus_ctx: &warpui::FocusContext, ctx: &mut ViewContext<Self>) {
        ctx.focus(&self.token_editor);
    }
}

impl TypedActionView for ApiTokenModal {
    type Action = ApiTokenModalAction;

    fn handle_action(&mut self, action: &Self::Action, ctx: &mut ViewContext<Self>) {
        match action {
            ApiTokenModalAction::SelectProvider(index) => {
                self.selected_provider_index = *index;
                let _ = self.selected_provider_index;
                ctx.notify();
            }
            ApiTokenModalAction::Close => ctx.emit(ApiTokenModalEvent::Close),
            ApiTokenModalAction::SaveClicked => {
                let token = self.token(ctx);
                match save_provider_token(VERCEL_PROVIDER_ID, &token) {
                    Ok(path) => {
                        self.error = None;
                        self.saved_message = Some(format!(
                            "Saved to {} — restart the embedded stack to apply.",
                            path.display()
                        ));
                        ctx.notify();
                        ctx.emit(ApiTokenModalEvent::Saved);
                    }
                    Err(e) => {
                        self.error = Some(e);
                        ctx.notify();
                    }
                }
            }
        }
    }
}
