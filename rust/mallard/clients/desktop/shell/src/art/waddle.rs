use crate::art::icon::raster;
use gpui_kit::{base::TestTextExt as _, *};
use std::time::Duration;

const BEAT: Duration = Duration::from_millis(180);
const STILL: (&str, &[u8]) = (
    "bottoms-up-still",
    include_bytes!("../../icon/small/icon-64.svg"),
);
const WADDLE: [(&str, &[u8]); 4] = [
    STILL,
    (
        "bottoms-up-left",
        include_bytes!("../../icon/small/waddle-left.svg"),
    ),
    STILL,
    (
        "bottoms-up-right",
        include_bytes!("../../icon/small/waddle-right.svg"),
    ),
];

#[derive(IntoElement)]
pub struct Waddle(pub Pixels);

#[derive(Default)]
struct Feet {
    hovered: bool,
    beat: usize,
    tick: Option<Task<()>>,
}

impl RenderOnce for Waddle {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let feet = window.use_keyed_state("bottoms-up", cx, |_, _| Feet::default());
        let still = cx.reduce_motion();
        let beat = feet.update(cx, |feet, cx| {
            if still || !feet.hovered {
                feet.beat = 0;
                feet.tick = None;
            } else if feet.tick.is_none() {
                feet.tick = Some(cx.spawn(async move |feet, cx| {
                    cx.background_executor().timer(BEAT).await;
                    _ = feet.update(cx, |feet, cx| {
                        feet.beat = (feet.beat + 1) % WADDLE.len();
                        feet.tick = None;
                        cx.notify();
                    });
                }));
            }
            feet.beat
        });
        let (name, svg) = WADDLE[beat];
        img(raster(name, |_| svg, self.0, window, cx))
            .id("bottoms-up")
            .test_support()
            .size(self.0)
            .flex_none()
            .test_alt_text(name)
            .on_hover(move |hovered, _, cx| {
                feet.update(cx, |feet, cx| {
                    feet.hovered = *hovered;
                    cx.notify();
                })
            })
    }
}
