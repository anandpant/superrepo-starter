use crate::art::icon::raster;
use gpui_kit::{base::TestTextExt as _, *};
use std::time::Duration;

const BEAT: Duration = Duration::from_millis(200);
const STILL: (&str, &[u8]) = (
    "dabble-still",
    include_bytes!("../../icon/dabble/still.svg"),
);
const PADDLE: [(&str, &[u8]); 4] = [
    STILL,
    ("dabble-left", include_bytes!("../../icon/dabble/left.svg")),
    STILL,
    (
        "dabble-right",
        include_bytes!("../../icon/dabble/right.svg"),
    ),
];

#[derive(IntoElement)]
pub struct Dabble {
    id: ElementId,
    side: Pixels,
}

impl Dabble {
    pub fn new(id: impl Into<ElementId>, side: Pixels) -> Self {
        Self {
            id: id.into(),
            side,
        }
    }
}

#[derive(Default)]
struct Paddle {
    beat: usize,
    tick: Option<Task<()>>,
}

impl RenderOnce for Dabble {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let paddle = window.use_keyed_state(self.id.clone(), cx, |_, _| Paddle::default());
        let still = cx.reduce_motion();
        let beat = paddle.update(cx, |paddle, cx| {
            if still {
                paddle.beat = 0;
                paddle.tick = None;
            } else if paddle.tick.is_none() {
                paddle.tick = Some(cx.spawn(async move |paddle, cx| {
                    cx.background_executor().timer(BEAT).await;
                    _ = paddle.update(cx, |paddle, cx| {
                        paddle.beat = (paddle.beat + 1) % PADDLE.len();
                        paddle.tick = None;
                        cx.notify();
                    });
                }));
            }
            paddle.beat
        });
        let (name, svg) = PADDLE[beat];
        img(raster(name, |_| svg, self.side, window, cx))
            .id(self.id)
            .test_support()
            .size(self.side)
            .flex_none()
            .test_alt_text(name)
    }
}
