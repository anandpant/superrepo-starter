use gpui_kit::*;

use crate::{
    app::{self, MallardWindow},
    composition::Composition,
};

pub fn launch(composition: Composition) {
    let app_id = composition.app_id;
    if let Some(agents) = &composition.agents {
        agents.prepare();
    }
    gpui_kit::application()
        .with_assets(crate::assets::Assets)
        .run(move |cx| {
            #[cfg(target_os = "macos")]
            crate::dock::set_unbundled_icon();
            gpui_kit::init(cx);
            app::init(composition, cx);
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            let options = WindowOptions {
                app_id: Some(app_id.into()),
                #[cfg(target_os = "linux")]
                icon: (cx.compositor_name() == "X11").then(|| {
                    image::load_from_memory_with_format(
                        include_bytes!("../icon/icon-512.png"),
                        image::ImageFormat::Png,
                    )
                    .expect("bundled Mallard icon")
                    .into_rgba8()
                    .into()
                }),
                ..app::window_options(WindowBounds::centered(None, size(px(1400.), px(900.)), cx))
            };
            if let Err(e) = gpui_kit::open_window(options, cx, |window, cx| {
                cx.new(|cx| MallardWindow::new(window, cx))
            }) {
                eprintln!("Couldn’t open the Mallard window. Check your graphical session and reopen Mallard. {e:#}");
                cx.quit();
            }
        });
}
