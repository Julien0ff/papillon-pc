//! Polices et icônes embarquées dans le programme.

use gpui::{App, AssetSource, Result, SharedString, Styled, Svg, px, svg};
use include_dir::{Dir, include_dir};
use papillon_core::color::Rgb;
use std::borrow::Cow;

static FILES: Dir = include_dir!("$CARGO_MANIFEST_DIR/assets");

pub const ICONS: &[&str] = &[
    "home",
    "calendar",
    "tasks",
    "grades",
    "text-bubble",
    "card",
    "cutlery",
    "chair",
    "newspaper",
    "gears",
    "check",
    "plus",
    "chevron-left",
    "chevron-right",
    "chevron-down",
    "cross",
    "map-pin",
    "user",
    "users",
    "clock",
    "play",
    "pause",
    "palette",
    "gallery",
    "sparkles",
    "sun",
    "moon",
    "color-theme",
    "font",
    "eye-off",
    "trash",
    "alert-triangle",
    "minus",
    "pen",
    "camera",
    "arrow-up",
    "paper",
    "link",
    "window-min",
    "window-max",
    "window-restore",
    "window-close",
    "papillon",
    "mot-papillon",
];

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(FILES.get_file(path).map(|f| Cow::Borrowed(f.contents())))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let files = FILES.get_dir(path).into_iter().flat_map(|d| d.files());
        Ok(files.filter_map(|f| f.path().to_str()).map(|p| p.to_owned().into()).collect())
    }
}

pub fn fonts() -> Vec<Cow<'static, [u8]>> {
    let files = FILES.get_dir("fonts").into_iter().flat_map(|d| d.files());
    files
        .filter(|f| f.path().extension().is_some_and(|e| e == "ttf" || e == "otf"))
        .map(|f| Cow::Borrowed(f.contents()))
        .collect()
}

pub fn load_fonts(cx: &App) -> Result<()> {
    cx.text_system().add_fonts(fonts())
}

pub fn icon(name: &'static str, size: f32, color: Rgb) -> Svg {
    debug_assert!(ICONS.contains(&name), "icône inconnue : {name}");
    svg().path(format!("icons/{name}.svg")).size(px(size)).flex_none().text_color(crate::hsla(color))
}
