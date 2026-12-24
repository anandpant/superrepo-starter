use crate::{app::theme::tokens, art::icon::raster};
use gpui_kit::{
    component::{IconName, IconNamed as _},
    *,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, IntoElement)]
pub enum Lab {
    Anthropic,
    Claude,
    OpenAi,
    Antigravity,
    Palantir,
    Cloudflare,
    Aws,
    Custom,
}

const SIDE: Pixels = px(16.);

impl Lab {
    pub const TINTED: [(&str, &[u8]); 4] = [
        (
            "labs/anthropic.svg",
            include_bytes!("../../icon/labs/anthropic.svg"),
        ),
        (
            "labs/openai.svg",
            include_bytes!("../../icon/labs/openai.svg"),
        ),
        (
            "labs/palantir.svg",
            include_bytes!("../../icon/labs/palantir.svg"),
        ),
        ("labs/aws.svg", include_bytes!("../../icon/labs/aws.svg")),
    ];

    fn coloured(self) -> Option<(&'static str, &'static [u8])> {
        match self {
            Lab::Cloudflare => Some((
                "lab-cloudflare",
                include_bytes!("../../icon/labs/cloudflare.svg"),
            )),
            Lab::Claude => Some(("lab-claude", include_bytes!("../../icon/labs/claude.svg"))),
            Lab::Antigravity => Some((
                "lab-antigravity",
                include_bytes!("../../icon/labs/antigravity.svg"),
            )),
            _ => None,
        }
    }

    fn tinted(self) -> SharedString {
        match self {
            Lab::Anthropic => Self::TINTED[0].0.into(),
            Lab::OpenAi => Self::TINTED[1].0.into(),
            Lab::Palantir => Self::TINTED[2].0.into(),
            Lab::Aws => Self::TINTED[3].0.into(),
            _ => IconName::SquareTerminal.path(),
        }
    }
}

impl RenderOnce for Lab {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        SizedLab(self, SIDE)
    }
}

#[derive(IntoElement)]
pub struct SizedLab(pub Lab, pub Pixels);

impl RenderOnce for SizedLab {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self(lab, side) = self;
        match lab.coloured() {
            Some((name, svg)) => img(raster(name, |_| svg, side, window, cx))
                .size(side)
                .flex_none()
                .into_any_element(),
            None => svg()
                .path(lab.tinted())
                .size(side)
                .flex_none()
                .text_color(tokens(cx).text())
                .into_any_element(),
        }
    }
}
