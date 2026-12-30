#[cfg(not(feature = "gallery"))]
mod accounts;
#[cfg(not(feature = "gallery"))]
mod branches;
mod commands;
#[cfg(feature = "gallery")]
mod gallery;
#[cfg(not(feature = "gallery"))]
mod history;
mod library;
mod repository;
#[cfg(not(feature = "gallery"))]
mod review;
mod shell;
#[cfg(not(feature = "gallery"))]
mod stacks;
#[cfg(not(feature = "gallery"))]
mod sync;
#[cfg(not(feature = "gallery"))]
mod worktrees;
use flux_core::Appearance;
use gpui::WindowAppearance;

use flux_core::{Preferences, Storage};
use gpui::{
    App, Bounds, Global, KeyBinding, Menu, MenuItem, TitlebarOptions, WindowBounds, WindowOptions,
    actions, prelude::*, px, size,
};
use tracing::{error, info, warn};

actions!(
    flux,
    [
        ToggleSidebar,
        OpenPalette,
        OpenSettings,
        OpenRepo,
        RefreshRepo,
        ManageBranches,
        ManageStacks,
        ManageWorktrees,
        ToggleHistory,
        InspectHistory,
        OpenBisect,
        CreateAction,
        CloneRepoAction,
        SwitchAction,
        NextAction,
        PreviousAction,
        ReopenAction,
        CloseRepo,
        Quit
    ]
);

#[derive(Default)]
struct Session {
    preferences: Preferences,
    changed: bool,
    storage: Option<Storage>,
}
impl Global for Session {}

fn apply_theme(cx: &mut App) {
    let a = cx.global::<Session>().preferences.appearance;
    cx.set_window_appearance(match a {
        Appearance::System => None,
        Appearance::Dark => Some(WindowAppearance::Dark),
        Appearance::Light => Some(WindowAppearance::Light),
    });
    sync_theme(cx.window_appearance(), cx);
}
fn sync_theme(system: WindowAppearance, cx: &mut App) {
    let dark = cx.global::<Session>().preferences.appearance.dark(matches!(
        system,
        WindowAppearance::Dark | WindowAppearance::VibrantDark
    ));
    if cx
        .try_global::<flux_ui::Theme>()
        .is_none_or(|t| t.dark != dark)
    {
        cx.set_global(flux_ui::Theme::new(dark));
        cx.refresh_windows();
    }
}

fn start(cx: &mut App) {
    cx.set_global(Session::default());
    apply_theme(cx);
    if !cfg!(feature = "gallery") {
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
                        apply_theme(cx);
                        cx.refresh_windows();
                    }
                }),
                Err(error) => warn!(%error, "preferences unavailable, using session defaults"),
            }
        })
        .detach();
    }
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
        KeyBinding::new(
            if commands::MAC {
                "cmd-shift-p"
            } else {
                "ctrl-shift-p"
            },
            OpenPalette,
            None,
        ),
        KeyBinding::new(
            if commands::MAC { "cmd-," } else { "ctrl-," },
            OpenSettings,
            None,
        ),
    ]);

    // A focused control can disappear during worker refresh. Keep the same
    // writer and draft safeguards when the action has no focused responder.
    cx.on_action(|_: &Quit, cx| {
        cx.defer(|cx| {
            if let Some(handle) = cx
                .windows()
                .into_iter()
                .find_map(|h| h.downcast::<shell::Shell>())
            {
                let _ = handle.update(cx, |s, w, cx| s.execute(commands::Command::Quit, w, cx));
            }
        })
    });
    let mut menus = vec![
        Menu::new("Flux").items([
            MenuItem::action("Appearance…", OpenSettings),
            MenuItem::separator(),
            MenuItem::action("Quit Flux", Quit),
        ]),
        Menu::new("View").items([
            MenuItem::action("Command Palette…", OpenPalette),
            MenuItem::action("Toggle Sidebar", ToggleSidebar),
        ]),
    ];
    if !cfg!(feature = "gallery") {
        cx.bind_keys([
            KeyBinding::new(
                if commands::MAC { "cmd-n" } else { "ctrl-n" },
                CreateAction,
                None,
            ),
            KeyBinding::new(
                if commands::MAC {
                    "cmd-shift-c"
                } else {
                    "ctrl-shift-c"
                },
                CloneRepoAction,
                None,
            ),
            KeyBinding::new(
                if commands::MAC { "cmd-p" } else { "ctrl-p" },
                SwitchAction,
                None,
            ),
            KeyBinding::new("ctrl-tab", NextAction, None),
            KeyBinding::new("ctrl-shift-tab", PreviousAction, None),
            KeyBinding::new(
                if commands::MAC {
                    "cmd-shift-t"
                } else {
                    "ctrl-shift-t"
                },
                ReopenAction,
                None,
            ),
            KeyBinding::new(
                if commands::MAC { "cmd-o" } else { "ctrl-o" },
                OpenRepo,
                None,
            ),
            KeyBinding::new(
                if commands::MAC { "cmd-r" } else { "ctrl-r" },
                RefreshRepo,
                None,
            ),
            KeyBinding::new(
                if commands::MAC {
                    "cmd-shift-w"
                } else {
                    "ctrl-shift-w"
                },
                CloseRepo,
                None,
            ),
        ]);
        menus.insert(
            1,
            Menu::new("Repository").items([
                MenuItem::action("Open Repository…", OpenRepo),
                MenuItem::action("Create repository", CreateAction),
                MenuItem::action("Clone repository", CloneRepoAction),
                MenuItem::action("Switch repository", SwitchAction),
                MenuItem::action("Next tab", NextAction),
                MenuItem::action("Previous tab", PreviousAction),
                MenuItem::action("Reopen closed tab", ReopenAction),
                MenuItem::action("Manage branches…", ManageBranches),
                MenuItem::action("Manage worktrees…", ManageWorktrees),
                MenuItem::action("Manage stacks…", ManageStacks),
                MenuItem::action("Toggle commit history", ToggleHistory),
                MenuItem::action("Inspect selected historical file", InspectHistory),
                MenuItem::action("Bisect from history selection", OpenBisect),
                MenuItem::action("Refresh Repository", RefreshRepo),
                MenuItem::action("Close Repository", CloseRepo),
            ]),
        );
    }
    cx.set_menus(menus);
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
        |w, cx| {
            w.observe_window_appearance(|w, cx| sync_theme(w.appearance(), cx))
                .detach();
            cx.new(|cx| {
                let mut shell = shell::Shell::new(w, cx);
                if !cfg!(feature = "gallery") {
                    shell.restore_library(cx);
                }
                shell
            })
        },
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
    #[cfg(unix)]
    if std::env::args_os().nth(1).as_deref() == Some("--flux-credential".as_ref()) {
        if flux_git::credential::helper().is_err() {
            std::process::exit(1)
        }
        return;
    }
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .init();
    info!(version = env!("CARGO_PKG_VERSION"), "starting Flux");
    #[cfg(not(feature = "gallery"))]
    let _profile = match Storage::discover().and_then(|s| s.lock_profile()) {
        Ok(lock) => lock,
        Err(_) => {
            error!(
                "Flux profile unavailable. Close any other Flux window or check local data permissions."
            );
            return;
        }
    };
    gpui_platform::application()
        .with_assets(flux_ui::Icons)
        .run(start);
}
