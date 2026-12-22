use crate::art::{duck::darken, icon::raster_sized};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{base::TestTextExt as _, *};
use std::borrow::Cow;
use std::time::Duration;

const DWELL: Duration = Duration::from_millis(100);
const BEAT: Duration = Duration::from_millis(60);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Frame {
    Closed,
    Half,
    Open,
}

use Frame::*;

const CHATTER: [Frame; 8] = [Half, Open, Half, Closed, Half, Open, Half, Closed];

impl Frame {
    fn dark_name(self) -> &'static str {
        match self {
            Closed => "bill-closed-dark",
            Half => "bill-half-dark",
            Open => "bill-open-dark",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Closed => "bill-closed",
            Half => "bill-half",
            Open => "bill-open",
        }
    }

    fn svg(self) -> &'static [u8] {
        match self {
            Closed => include_bytes!("../../icon/ducks/head/closed.svg"),
            Half => include_bytes!("../../icon/ducks/head/half.svg"),
            Open => include_bytes!("../../icon/ducks/head/open.svg"),
        }
    }
}

#[derive(PartialEq)]
enum Motion {
    Still,
    Waiting,
    Chattering,
}

pub struct Bill {
    side: Pixels,
    frame: Frame,
    motion: Motion,
    _timer: Task<()>,
}

impl Bill {
    pub fn new(side: Pixels) -> Self {
        Self {
            side,
            frame: Closed,
            motion: Motion::Still,
            _timer: Task::ready(()),
        }
    }

    pub fn hover(&mut self, hovered: bool, cx: &mut Context<Self>) {
        match (&self.motion, hovered) {
            (Motion::Still, true) if !cx.reduce_motion() => {
                let dwell = cx.background_executor().timer(DWELL);
                self.motion = Motion::Waiting;
                self._timer = cx.spawn(async move |this, cx| {
                    dwell.await;
                    _ = this.update(cx, |this, cx| this.chatter(cx));
                });
            }
            (Motion::Waiting, false) => {
                self.motion = Motion::Still;
                self._timer = Task::ready(());
            }
            _ => {}
        }
    }

    pub fn chatter(&mut self, cx: &mut Context<Self>) {
        if self.motion == Motion::Chattering || cx.reduce_motion() {
            return;
        }
        self.motion = Motion::Chattering;
        self._timer = cx.spawn(async move |this, cx| {
            for frame in CHATTER {
                cx.background_executor().timer(BEAT).await;
                let shown = this.update(cx, |this, cx| {
                    this.frame = frame;
                    cx.notify();
                });
                if shown.is_err() {
                    return;
                }
            }
            _ = this.update(cx, |this, _| this.motion = Motion::Still);
        });
    }
}

#[derive(IntoElement)]
pub struct Head(pub Pixels);

impl RenderOnce for Head {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        img(Closed.image(self.0, window, cx))
            .w(self.0 * (100. / 62.))
            .h(self.0)
            .flex_none()
    }
}

impl Frame {
    fn image(self, side: Pixels, window: &Window, cx: &mut App) -> std::sync::Arc<RenderImage> {
        let bounds = size(side * (100. / 62.), side);
        if cx.theme().is_dark() {
            raster_sized(
                self.dark_name(),
                |_| Cow::Owned(darken(self.svg())),
                bounds,
                window,
                cx,
            )
        } else {
            raster_sized(
                self.name(),
                |_| Cow::Borrowed(self.svg()),
                bounds,
                window,
                cx,
            )
        }
    }
}

impl Render for Bill {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let frame = self.frame;
        let bounds = size(self.side * (100. / 62.), self.side);
        img(frame.image(self.side, window, cx))
            .id("bill")
            .test_support()
            .w(bounds.width)
            .h(bounds.height)
            .flex_none()
            .test_alt_text(frame.name())
    }
}
