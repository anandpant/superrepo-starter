mod palette;

use std::rc::Rc;

use gpui_kit::{
    App, BoxShadow, Hsla, Pixels, Rems, SharedString, Styled as _,
    component::{
        ActiveTheme as _, Sizable as _, Theme,
        button::{Button, ButtonVariants as _},
        tab::{Tab, TabBar},
    },
    point, px, rems,
};

pub fn init(cx: &mut App) {
    let (light, dark) = palette::themes();
    Theme::update(cx, |theme| {
        theme.light_theme = Rc::new(light);
        theme.dark_theme = Rc::new(dark);
    });
    Theme::change(cx.theme().mode, None, cx);
}

#[derive(Clone, Copy)]
pub struct Tokens<'a>(&'a Theme);

pub fn tokens(cx: &App) -> Tokens<'_> {
    Tokens(cx.theme())
}

impl Tokens<'_> {
    pub fn surface(&self) -> Hsla {
        self.0.background
    }

    pub fn sidebar(&self) -> Hsla {
        self.0.sidebar
    }

    pub fn panel(&self) -> Hsla {
        self.0.title_bar
    }

    pub fn hover(&self) -> Hsla {
        self.0.secondary_hover
    }

    pub fn raised(&self) -> Hsla {
        self.0.muted
    }

    pub fn danger_surface(&self) -> Hsla {
        self.0.danger.opacity(0.06)
    }

    pub fn text(&self) -> Hsla {
        self.0.foreground
    }

    pub fn text_muted(&self) -> Hsla {
        self.0.muted_foreground
    }

    pub fn text_faint(&self) -> Hsla {
        self.0.muted_foreground.opacity(0.6)
    }

    pub fn border(&self) -> Hsla {
        self.0.border
    }

    pub fn edge(&self) -> Hsla {
        self.0.input
    }

    pub fn border_hover(&self) -> Hsla {
        self.0.muted_foreground
    }

    #[allow(clippy::misnamed_getters)]
    pub fn accent(&self) -> Hsla {
        self.0.primary
    }

    pub fn link(&self) -> Hsla {
        self.0.link
    }

    pub fn success(&self) -> Hsla {
        self.0.success
    }

    pub fn warning(&self) -> Hsla {
        self.0.warning
    }

    pub fn danger(&self) -> Hsla {
        self.0.danger
    }

    pub fn mono_font(&self) -> SharedString {
        self.0.mono_font_family.clone()
    }

    pub fn mono_size(&self) -> Pixels {
        self.0.mono_font_size
    }

    pub fn radius(&self) -> Rems {
        rems(0.375)
    }

    pub fn radius_small(&self) -> Rems {
        rems(0.25)
    }

    pub fn radius_large(&self) -> Rems {
        rems(0.5)
    }
}

pub trait Controls {
    fn primary_button(self) -> Self;
    fn secondary_button(self) -> Self;
    fn quiet_button(self) -> Self;
    fn toolbar_button(self) -> Self;
    fn inline_button(self) -> Self;
    fn recovery_button(self) -> Self;
    fn link_button(self) -> Self;
}

impl Controls for Button {
    fn primary_button(self) -> Self {
        self.primary().small()
    }

    fn secondary_button(self) -> Self {
        self.small()
    }

    fn quiet_button(self) -> Self {
        self.small()
    }

    fn toolbar_button(self) -> Self {
        self.xsmall().h_6().px_1()
    }

    fn inline_button(self) -> Self {
        self.ghost().xsmall()
    }

    fn recovery_button(self) -> Self {
        self.small()
    }

    fn link_button(self) -> Self {
        self.link().small()
    }
}

pub trait Tabs {
    fn sidebar_tabs(self, cx: &App) -> Self;
    fn view_tabs(self, cx: &App) -> Self;
}

impl Tabs for TabBar {
    fn sidebar_tabs(self, cx: &App) -> Self {
        self.segmented()
            .xsmall()
            .border_1()
            .border_color(tokens(cx).edge())
    }

    fn view_tabs(self, cx: &App) -> Self {
        self.segmented()
            .xsmall()
            .border_1()
            .border_color(tokens(cx).edge())
    }
}

pub trait QueryTabStyle {
    fn query_tab(self, selected: bool, cx: &App) -> Self;
}

impl QueryTabStyle for Tab {
    fn query_tab(self, selected: bool, cx: &App) -> Self {
        if !selected {
            return self;
        }
        self.shadow(vec![BoxShadow {
            color: tokens(cx).accent(),
            offset: point(px(0.), px(2.)),
            blur_radius: px(0.),
            spread_radius: px(0.),
            inset: true,
        }])
    }
}
