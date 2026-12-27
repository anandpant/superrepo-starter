use gpui_kit::{
    component::{h_flex, v_flex},
    prelude::FluentBuilder as _,
    *,
};

use super::{Graph, Row, size};
use crate::{
    app::theme::tokens,
    notebook::{
        panel::{Hovered, Notebook},
        view::text,
    },
    workbench::catalog::Catalog,
};

const GUIDE: Pixels = px(14.);
const LINE_X: Pixels = px(6.);

#[derive(Clone, Copy)]
enum Guide {
    Blank,
    Through,
    Tee,
    Corner,
}

impl Notebook {
    pub(in crate::notebook) fn query_graph(
        &self,
        graph: &Graph,
        catalog: Option<&Catalog>,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let rows: Vec<AnyElement> = graph
            .trees()
            .into_iter()
            .map(|tree| {
                v_flex()
                    .children(
                        tree.iter()
                            .map(|row| self.graph_row(graph, row, catalog, cx)),
                    )
                    .into_any_element()
            })
            .collect();
        v_flex()
            .id("query-graph")
            .test_support()
            .gap_2()
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Tables"),
            )
            .child(v_flex().gap_2().children(rows))
    }

    fn graph_row(
        &self,
        graph: &Graph,
        row: &Row,
        catalog: Option<&Catalog>,
        cx: &Context<Self>,
    ) -> AnyElement {
        let theme = tokens(cx);
        let node = &graph.nodes[row.node];
        let hovered_step = match &self.hovered {
            Some(Hovered::Step(id)) => self.step(*id),
            _ => None,
        };
        let lit = match &self.hovered {
            Some(Hovered::Table(key)) => key == &node.key,
            Some(Hovered::Step(_)) => hovered_step.is_some_and(|s| s.reads.reads(&node.key)),
            None => false,
        };
        let line = theme.border_hover().opacity(0.5);
        let ancestors = || {
            row.guides
                .iter()
                .map(move |&on| guide(if on { Guide::Through } else { Guide::Blank }, line))
        };
        let lines: Vec<AnyElement> = row
            .via
            .map(|(edge, parent)| (edge, graph.label(edge, parent)))
            .into_iter()
            .chain(
                row.also
                    .iter()
                    .map(|&(edge, _)| (edge, graph.label(edge, row.node))),
            )
            .flat_map(|(edge, pairs)| {
                let joined = hovered_step.is_some_and(|s| graph.joined_by(&s.reads, edge));
                let color = if joined { theme.link() } else { theme.text() };
                pairs
                    .into_iter()
                    .map(move |pair| join_line(pair, color, cx).into_any_element())
            })
            .collect();
        let key = node.key.clone();
        let size = catalog.and_then(|c| size(c, &node.key));
        let card = h_flex()
            .id(("query-table", row.node))
            .test_support()
            .my_1()
            .min_w_0()
            .flex_wrap()
            .gap_x_2()
            .px_2()
            .py_1()
            .border_1()
            .rounded(theme.radius_small())
            .border_color(theme.border())
            .bg(theme.surface())
            .when(lit, |el| {
                el.border_color(theme.link()).bg(theme.link().opacity(0.08))
            })
            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                this.hover(Hovered::Table(key.clone()), *hovered, cx)
            }))
            .child(
                v_flex()
                    .min_w_0()
                    .when_some(node.folder.clone(), |el, folder| {
                        el.child(
                            div()
                                .truncate()
                                .text_xs()
                                .text_color(theme.text_muted())
                                .child(text(folder)),
                        )
                    })
                    .child(
                        div()
                            .text_sm()
                            .font_family(theme.mono_font())
                            .font_weight(FontWeight::MEDIUM)
                            .child(text(node.title.clone())),
                    ),
            )
            .when_some(size, |el, size| {
                el.child(
                    div()
                        .flex_shrink_0()
                        .text_xs()
                        .text_color(theme.text_muted())
                        .child(text(size)),
                )
            });
        let elbow = row
            .via
            .map(|_| if row.last { Guide::Corner } else { Guide::Tee });
        v_flex()
            .when(!lines.is_empty(), |el| {
                el.child(
                    h_flex()
                        .items_stretch()
                        .children(ancestors())
                        .child(guide(Guide::Through, line))
                        .child(v_flex().min_w_0().pt_1().pl_1().children(lines)),
                )
            })
            .child(
                h_flex()
                    .items_stretch()
                    .children(ancestors())
                    .when_some(elbow, |el, elbow| el.child(guide(elbow, line)))
                    .child(h_flex().min_w_0().child(card)),
            )
            .into_any_element()
    }
}

fn guide(kind: Guide, color: Hsla) -> impl IntoElement {
    let vertical = || div().absolute().top_0().left(LINE_X).w(px(1.)).bg(color);
    let horizontal = || {
        div()
            .absolute()
            .top(relative(0.5))
            .left(LINE_X)
            .right_0()
            .h(px(1.))
            .bg(color)
    };
    div()
        .relative()
        .flex_shrink_0()
        .w(GUIDE)
        .map(|el| match kind {
            Guide::Blank => el,
            Guide::Through => el.child(vertical().bottom_0()),
            Guide::Tee => el.child(vertical().bottom_0()).child(horizontal()),
            Guide::Corner => el
                .child(vertical().bottom(relative(0.5)))
                .child(horizontal()),
        })
}

fn join_line(pair: [String; 4], color: Hsla, cx: &App) -> impl IntoElement {
    let theme = tokens(cx);
    let [near, near_column, far, far_column] = pair;
    let side = |table: String, column: String| {
        h_flex()
            .child(
                div()
                    .text_color(theme.text_muted())
                    .child(text(format!("{table}."))),
            )
            .child(div().text_color(color).child(text(column)))
    };
    h_flex()
        .flex_wrap()
        .gap_1()
        .text_xs()
        .font_family(theme.mono_font())
        .child(side(near, near_column))
        .child(div().text_color(theme.text_muted()).child(text("=")))
        .child(side(far, far_column))
}
