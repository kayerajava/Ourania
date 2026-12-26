#![windows_subsystem = "windows"]

mod app;
mod claude;
mod discord;
mod files;
mod mc;
mod menu;
mod placeholders;
mod settings;
mod signs;
mod themes;

use gpui_kit::component::TitleBar;
use gpui_kit::*;

fn main() {
    // A folder to work in, files to open, or both.
    let start = std::env::args_os().skip(1).filter_map(|arg| std::path::absolute(arg).ok()).collect();
    gpui_kit::application().with_assets(app::Assets).run(move |cx| {
        gpui_kit::init(cx);
        app::init(cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::centered(None, size(px(1440.), px(900.)), cx)),
            window_min_size: Some(size(px(1000.), px(640.))),
            show: !cfg!(feature = "driver"),
            focus: !cfg!(feature = "driver"),
            ..TitleBar::window_options()
        };
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        gpui_kit::open_window(options, cx, |window, cx| {
            window.set_window_title("Ourania");
            cx.new(|cx| app::Ourania::new(start, window, cx))
        })
        .detach_and_log_err(cx);
    });
}
