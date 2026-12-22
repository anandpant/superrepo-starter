use gpui_kit::*;
use std::{borrow::Cow, collections::HashMap, sync::Arc};

#[derive(Default)]
struct Rasters(HashMap<(&'static str, i32, i32), Arc<RenderImage>>);

impl Global for Rasters {}

pub(crate) fn raster(
    name: &'static str,
    svg: impl FnOnce(i32) -> &'static [u8],
    side: Pixels,
    window: &Window,
    cx: &mut App,
) -> Arc<RenderImage> {
    raster_sized(
        name,
        |pixels| Cow::Borrowed(svg(pixels.width)),
        size(side, side),
        window,
        cx,
    )
}

pub(crate) fn raster_sized(
    name: &'static str,
    svg: impl FnOnce(Size<i32>) -> Cow<'static, [u8]>,
    bounds: Size<Pixels>,
    window: &Window,
    cx: &mut App,
) -> Arc<RenderImage> {
    let scale = window.scale_factor();
    let pixels = bounds.map(|side| (f32::from(side) * scale).round() as i32);
    let renderer = cx.svg_renderer();
    cx.default_global::<Rasters>()
        .0
        .entry((name, pixels.width, pixels.height))
        .or_insert_with(|| {
            let parsed = renderer.parse_svg(&svg(pixels)).expect("bundled mark");
            renderer
                .render_parsed(&parsed, SvgSize::ExactSize(pixels.map(DevicePixels)))
                .expect("render bundled mark")
        })
        .clone()
}

#[derive(IntoElement)]
pub(crate) struct Mark(pub Pixels);

impl RenderOnce for Mark {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let image = raster(
            "mallard",
            |pixels| match pixels {
                ..=16 => include_bytes!("../../icon/small/icon-16.svg"),
                17..=32 => include_bytes!("../../icon/small/icon-32.svg"),
                _ => include_bytes!("../../icon/small/icon-64.svg"),
            },
            self.0,
            window,
            cx,
        );
        img(image)
            .id("mallard-mark")
            .test_support()
            .size(self.0)
            .flex_none()
    }
}
