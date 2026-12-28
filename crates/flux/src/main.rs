mod shell;

use flux_core::{Preferences, Storage};
use gpui::{
    App, Bounds, Global, KeyBinding, Menu, MenuItem, TitlebarOptions, WindowBounds, WindowOptions,
    actions, prelude::*, px, size,
};
use tracing::{error, info, warn};

actions!(flux, [ToggleSidebar, Quit]);

#[derive(Default)]
struct Session {
    preferences: Preferences,
    changed: bool,
    storage: Option<Storage>,
}
impl Global for Session {}

fn toggle_sidebar(cx: &mut App) {
    let session = cx.global_mut::<Session>();
    session.preferences.sidebar_hidden ^= true;
    session.changed = true;
    info!(
        hidden = session.preferences.sidebar_hidden,
        "sidebar toggled"
    );
    cx.refresh_windows();
}

fn start(cx: &mut App) {
    cx.set_global(Session::default());
    let load = cx.background_spawn(async {
        let storage = Storage::discover()?;
        storage.load().map(|prefs| (storage, prefs))
    });
    cx.spawn(async move |cx| {
        match load.await {
            Ok((storage, prefs)) => cx.update(|cx| {
                let session = cx.global_mut::<Session>();
                session.storage = Some(storage);
                // A click during startup takes precedence over the saved preference.
                if !session.changed {
                    session.preferences = prefs;
                    cx.refresh_windows();
                }
            }),
            Err(error) => warn!(%error, "preferences unavailable, using session defaults"),
        }
    })
    .detach();

    cx.on_app_quit(|cx| {
        let session = cx.remove_global::<Session>();
        cx.background_spawn(async move {
            if session.changed
                && let Some(storage) = session.storage
                && let Err(error) = storage.save(session.preferences)
            {
                warn!(%error, "could not save preferences");
            }
            info!("shutdown complete");
        })
    })
    .detach();
    cx.on_window_closed(|cx, _| {
        if cx.windows().is_empty() {
            cx.quit();
        }
    })
    .detach();

    let (toggle, quit) = if cfg!(target_os = "macos") {
        ("cmd-b", "cmd-q")
    } else {
        ("ctrl-b", "ctrl-q")
    };
    cx.bind_keys([
        KeyBinding::new(toggle, ToggleSidebar, None),
        KeyBinding::new(quit, Quit, None),
    ]);
    cx.on_action(|_: &ToggleSidebar, cx| toggle_sidebar(cx));
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.set_menus([
        Menu::new("Flux").items([MenuItem::action("Quit Flux", Quit)]),
        Menu::new("View").items([MenuItem::action("Toggle Sidebar", ToggleSidebar)]),
    ]);

    let bounds = Bounds::centered(None, size(px(1000.), px(660.)), cx);
    let open = cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(600.), px(360.))),
            titlebar: Some(TitlebarOptions {
                title: Some("Flux".into()),
                ..Default::default()
            }),
            ..Default::default()
        },
        |_, cx| cx.new(|_| shell::Shell),
    );
    cx.spawn(async move |cx| match open.await {
        Ok(_) => cx.update(|cx| {
            cx.activate(true);
            info!("window opened");
        }),
        Err(error) => {
            error!(?error, "window creation failed");
            cx.update(|cx| cx.quit());
        }
    })
    .detach();
}

fn main() {
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .init();
    info!(version = env!("CARGO_PKG_VERSION"), "starting Flux");
    gpui_platform::application().run(start);
}
