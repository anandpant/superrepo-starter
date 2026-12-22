mod connections;
pub mod status;
mod tile;

use std::rc::Rc;

use gpui_kit::{component::v_flex, *};
use mallard_source::Location;

pub use status::Line;

use crate::{
    app::{Page, theme::tokens},
    art::duck::Duck,
    composition::{HomeTile, WindowFeature},
    notebook::Notebook,
};
use connections::Connections;

pub struct Home {
    notebook: Entity<Notebook>,
    features: Vec<Rc<dyn WindowFeature>>,
    connections: Connections,
    hovered: Option<Duck>,
    plays: [usize; 3],
    checking: Task<()>,
    focus: FocusHandle,
    _observing: Subscription,
}

impl Home {
    pub(crate) fn new(notebook: Entity<Notebook>, cx: &mut Context<Self>) -> Self {
        Self {
            _observing: cx.observe(&notebook, |_, _, cx| cx.notify()),
            notebook,
            features: vec![],
            connections: Connections::Checking,
            hovered: None,
            plays: [0; 3],
            checking: Task::ready(()),
            focus: cx.focus_handle(),
        }
    }

    pub(crate) fn set_features(&mut self, features: Vec<Rc<dyn WindowFeature>>) {
        self.features = features;
    }

    pub(crate) fn refresh(&mut self, sources: Vec<Location>, cx: &mut Context<Self>) {
        let check = connections::check(sources, cx);
        self.checking = cx.spawn(async move |this, cx| {
            let checked = check.await;
            _ = this.update(cx, |this, cx| {
                this.connections = Connections::Checked(checked);
                cx.notify();
            });
        });
    }

    fn hover(&mut self, duck: Duck, hovered: bool, cx: &mut Context<Self>) {
        if hovered {
            if self.hovered != Some(duck) {
                self.plays[duck as usize] += 1;
            }
            self.hovered = Some(duck);
        } else if self.hovered == Some(duck) {
            self.hovered = None;
            self.plays[duck as usize] += 1;
        } else {
            return;
        }
        cx.notify();
    }
}

impl Render for Home {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let viewport = window.viewport_size();
        let notebook = self.notebook.read(cx);
        let tiles: Vec<HomeTile> = [HomeTile {
            duck: Duck::Explore,
            title: "Explore",
            line: self.connections.line(cx),
            page: Page::Explore,
        }]
        .into_iter()
        .chain(self.features.iter().flat_map(|f| f.home_tiles(cx)))
        .chain([HomeTile {
            duck: Duck::Bill,
            title: "Bill",
            line: status::bill(notebook.is_loaded(), &notebook.rows),
            page: Page::Bill,
        }])
        .collect();
        let wide = tiles.len() > 2;
        let art = (viewport.height * 0.34).clamp(px(200.), px(290.));
        let tiles = tiles.into_iter().map(|t| {
            let hovered = self.hovered == Some(t.duck);
            let play = self.plays[t.duck as usize];
            tile::tile(t, art, hovered, play, cx)
        });
        let strip = self.features.iter().find_map(|f| f.home_strip(cx));
        v_flex()
            .id("home")
            .test_support()
            .track_focus(&self.focus)
            .size_full()
            .overflow_y_scroll()
            .bg(tokens(cx).surface())
            .child(
                v_flex()
                    .flex_1()
                    .w_full()
                    .max_w(if wide { px(1180.) } else { px(800.) })
                    .mx_auto()
                    .px_8()
                    .pt_8()
                    .pb_6()
                    .justify_center()
                    .child(gpui_kit::component::h_flex().gap_6().children(tiles)),
            )
            .children(strip)
    }
}

impl Focusable for Home {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}
