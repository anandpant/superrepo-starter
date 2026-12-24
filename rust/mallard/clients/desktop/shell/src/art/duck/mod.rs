mod motion;

use std::{borrow::Cow, ops::Range};

use gpui_kit::{component::ActiveTheme as _, *};
use motion::{Part, Pose};

use crate::art::icon::raster_sized;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Duck {
    Explore,
    Transforms,
    Bill,
}

enum Layer {
    Still(&'static str, &'static str, &'static [u8]),
    Moving(Part, Range<usize>),
}

macro_rules! still {
    ($name:literal) => {
        Layer::Still(
            concat!("duck-", $name),
            concat!("duck-", $name, "-dark"),
            include_bytes!(concat!("../../../icon/ducks/", $name, ".svg")),
        )
    };
}

macro_rules! passes {
    ($($name:literal),+ $(,)?) => {
        pub const PASSES: &[(&str, &[u8])] = &[$((
            concat!("ducks/", $name, ".svg"),
            include_bytes!(concat!("../../../icon/ducks/", $name, ".svg")),
        )),+];
    };
}

passes!(
    "explore/glass-0-prop",
    "explore/glass-1-ink",
    "explore/glass-2-prop",
    "explore/glass-3-ink",
    "explore/glass-4-prop2",
    "explore/glass-5-ink",
    "explore/goggles-0-ink",
    "explore/goggles-1-prop",
    "explore/goggles-2-ink",
    "explore/goggles-3-white",
    "transforms/wrench-0-prop",
    "transforms/wrench-1-ink",
    "transforms/wrench-2-prop",
    "transforms/wrench-3-ink",
    "transforms/hat-0-prop",
    "transforms/hat-1-ink",
    "bill/jaw-0-bill",
    "bill/jaw-1-ink",
    "bill/bubble-0-paper",
    "bill/bubble-1-ink",
);

const VIEW: Size<f32> = Size {
    width: 160.,
    height: 140.,
};

const LIGHT: [(&str, &str); 7] = [
    ("#2b2f36", "#15171a"),
    ("#fff3d4", "#f4e7c4"),
    ("#f5dfa6", "#e6cf92"),
    ("#f2902f", "#ee8a2a"),
    ("#a6cffa", "#8fbdea"),
    ("#c3c8cf", "#9aa1ab"),
    ("\"#ffffff\"", "\"#eef0f2\""),
];

fn role(name: &str, dark: bool) -> Hsla {
    let role = name
        .trim_end_matches(".svg")
        .rsplit('-')
        .next()
        .unwrap_or("ink");
    let hex = match (role, dark) {
        ("prop", false) => 0xa6cffa,
        ("prop", true) => 0x8fbdea,
        ("prop2", false) => 0xc3c8cf,
        ("prop2", true) => 0x9aa1ab,
        ("bill", false) => 0xf2902f,
        ("bill", true) => 0xee8a2a,
        ("paper", true) => 0xeef0f2,
        ("paper" | "white", _) => 0xffffff,
        (_, false) => 0x2b2f36,
        (_, true) => 0x15171a,
    };
    rgb(hex).into()
}

pub(crate) fn ink(dark: bool) -> Hsla {
    role("ink", dark)
}

pub(crate) fn darken(svg: &[u8]) -> Vec<u8> {
    let mut text = String::from_utf8_lossy(svg).into_owned();
    for (light, dark) in LIGHT {
        text = text.replace(light, dark);
    }
    text.into_bytes()
}

impl Duck {
    fn layers(self) -> Vec<Layer> {
        match self {
            Duck::Explore => vec![
                still!("explore/body"),
                Layer::Moving(Part::Glass, 0..6),
                still!("explore/wing"),
                Layer::Moving(Part::Goggles, 6..10),
            ],
            Duck::Transforms => vec![
                still!("transforms/body"),
                Layer::Moving(Part::Wrench, 10..14),
                still!("transforms/wing"),
                Layer::Moving(Part::Hat, 14..16),
            ],
            Duck::Bill => vec![
                still!("bill/body"),
                Layer::Moving(Part::Jaw, 16..18),
                still!("bill/face"),
                Layer::Moving(Part::Bubble, 18..20),
            ],
        }
    }
}

#[derive(IntoElement)]
pub struct DuckArt {
    duck: Duck,
    width: Pixels,
    hovered: bool,
    play: usize,
}

impl DuckArt {
    pub fn new(duck: Duck, width: Pixels, hovered: bool, play: usize) -> Self {
        Self {
            duck,
            width,
            hovered,
            play,
        }
    }
}

fn transformation(part: Part, pose: Pose, k: f32) -> Transformation {
    let (pivot_x, pivot_y) = part.pivot();
    let (center_x, center_y) = (VIEW.width / 2., VIEW.height / 2.);
    let (sin, cos) = pose.turn.to_radians().sin_cos();
    let (vx, vy) = (
        center_x - pivot_x + pose.before.0,
        center_y - pivot_y + pose.before.1,
    );
    let shift_x = pivot_x + pose.scale * (cos * vx - sin * vy) + pose.after.0 - center_x;
    let shift_y = pivot_y + pose.scale * (sin * vx + cos * vy) + pose.after.1 - center_y;
    Transformation::rotate(radians(pose.turn.to_radians()))
        .with_scaling(size(pose.scale, pose.scale))
        .with_translation(point(px(shift_x * k), px(shift_y * k)))
        .with_alpha(part.opacity(pose))
}

impl RenderOnce for DuckArt {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let dark = cx.theme().is_dark();
        let still = cx.reduce_motion();
        let k = f32::from(self.width) / VIEW.width;
        let bounds = size(self.width, px(VIEW.height * k));
        let (hovered, play) = (self.hovered, self.play);
        let mut art = div()
            .relative()
            .flex_none()
            .w(bounds.width)
            .h(bounds.height);
        for layer in self.duck.layers() {
            art = match layer {
                Layer::Still(name, dark_name, svg) => {
                    let image = if dark {
                        raster_sized(dark_name, |_| Cow::Owned(darken(svg)), bounds, window, cx)
                    } else {
                        raster_sized(name, |_| Cow::Borrowed(svg), bounds, window, cx)
                    };
                    art.child(
                        img(image)
                            .absolute()
                            .top_0()
                            .left_0()
                            .w(bounds.width)
                            .h(bounds.height),
                    )
                }
                Layer::Moving(part, range) => {
                    art.children(PASSES[range].iter().map(move |(name, _)| {
                        let pass = svg()
                            .path(*name)
                            .absolute()
                            .top_0()
                            .left_0()
                            .w(bounds.width)
                            .h(bounds.height)
                            .text_color(role(name, dark));
                        let id = if part.holds() {
                            ElementId::Name(format!("{name}-{play}-{hovered}").into())
                        } else {
                            ElementId::Name(format!("{name}-{play}").into())
                        };
                        if play == 0 || still {
                            let pose = if still {
                                part.still(hovered)
                            } else {
                                part.rest()
                            };
                            pass.with_transformation(transformation(part, pose, k))
                                .into_any_element()
                        } else if part.holds() {
                            pass.with_animation(
                                id,
                                Animation::new(part.duration()),
                                move |el, t| {
                                    el.with_transformation(transformation(
                                        part,
                                        part.toward(hovered, t),
                                        k,
                                    ))
                                },
                            )
                            .into_any_element()
                        } else {
                            pass.with_animation(
                                id,
                                Animation::new(part.duration()),
                                move |el, t| {
                                    el.with_transformation(transformation(part, part.once(t), k))
                                },
                            )
                            .into_any_element()
                        }
                    }))
                }
            };
        }
        if self.duck == Duck::Bill {
            art = art.child(quack(k, hovered, play, still, ink(dark)));
        }
        art
    }
}

fn quack(k: f32, hovered: bool, play: usize, still: bool, color: Hsla) -> AnyElement {
    let words = div()
        .absolute()
        .left(px(100. * k))
        .top(px(4. * k))
        .w(px(56. * k))
        .h(px(28. * k))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(13. * k))
        .font_weight(FontWeight::BOLD)
        .text_color(color)
        .child("quack");
    if play == 0 || still {
        words
            .opacity(if hovered && still { 1. } else { 0. })
            .into_any_element()
    } else {
        words
            .with_animation(
                ElementId::Name(format!("quack-{play}-{hovered}").into()),
                Animation::new(Part::Bubble.duration()),
                move |el, t| el.opacity(Part::Bubble.words(t, hovered)),
            )
            .into_any_element()
    }
}
