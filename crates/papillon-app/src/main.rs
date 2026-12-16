#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use anyhow::Context as _;
use gpui::{
    App, AppContext, Bounds, TitlebarOptions, WindowBackgroundAppearance, WindowBounds, WindowDecorations,
    WindowOptions, point, px, size,
};
use papillon_app::{
    live::{ACCOUNTS, cache_key},
    screens::menu::CANTEEN,
    shell::{Shell, bind_keys},
    state::AppState,
};
use papillon_core::account::Account;
use papillon_services::{ent, sync::Sync, update::Updater};
use papillon_store::Store;
use papillon_ui::assets::{Assets, load_fonts};
use std::sync::Arc;

fn main() -> anyhow::Result<()> {
    // L'appli se relance elle-même pour afficher la fenêtre de l'ENT
    if std::env::args().nth(1).as_deref() == Some(ent::ARGUMENT) {
        ent::show();
    }
    let updater = Updater::real(env!("CARGO_PKG_VERSION")).map(Arc::new);
    let folder = dirs::data_dir().context("dossier de données introuvable")?.join("papillon-pc");
    let (store, recovered) = Store::open_or_recover(&folder.join("papillon.db"));
    let accounts: Vec<Account> = store.load(ACCOUNTS).unwrap_or_default();
    let services = accounts.iter().flat_map(|a| &a.services);
    let caches = services.filter_map(|s| Some((s.id.clone(), store.load(&cache_key(&s.id))?))).collect();
    let mut state = AppState::new(store.load_settings(), accounts, caches, chrono::Local::now().naive_local());
    state.canteen = store.load(CANTEEN).unwrap_or_default();

    gpui_platform::application().with_assets(Assets).run(move |cx: &mut App| {
        if let Err(error) = load_fonts(cx) {
            eprintln!("Polices non chargées : {error}");
        }
        bind_keys(cx);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(1440.0), px(900.0)), cx))),
            window_min_size: Some(size(px(900.0), px(600.0))),
            titlebar: Some(TitlebarOptions {
                title: Some("Papillon PC".into()),
                appears_transparent: true,
                traffic_light_position: Some(point(px(13.0), px(12.0))),
            }),
            // La barre de titre est dessinée par l'appli, la même sur tous les systèmes
            window_decorations: Some(WindowDecorations::Client),
            window_background: if cfg!(any(windows, target_os = "macos")) {
                WindowBackgroundAppearance::Opaque
            } else {
                WindowBackgroundAppearance::Transparent
            },
            app_owns_titlebar_drag: true,
            app_id: Some("papillon-pc".into()),
            icon: image::load_from_memory(include_bytes!("../icone.png")).ok().map(|i| Arc::new(i.into_rgba8())),
            ..Default::default()
        };
        let opened = cx.open_window(options, move |window, cx| {
            cx.new(|cx| {
                let mut shell = Shell::new(state, Some(store), window, cx);
                shell.sync = Some(Arc::new(Sync::real()));
                shell.updater = updater;
                shell.folder = Some(folder);
                shell.downloads = dirs::download_dir().or_else(dirs::home_dir).map(|f| f.join("Papillon PC"));
                shell.refresh(false, cx);
                shell.load_menus(false, cx);
                shell.check_update(false, cx);
                if recovered {
                    shell.notice = Some("Tes réglages étaient illisibles. Papillon est reparti de zéro.".into());
                }
                shell
            })
        });
        cx.spawn(async move |cx| {
            if let Err(error) = opened.await {
                eprintln!("Impossible d'ouvrir la fenêtre : {error:#}");
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
        cx.activate(true);
    });
    Ok(())
}
