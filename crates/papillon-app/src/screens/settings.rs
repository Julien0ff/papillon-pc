//! Réglages : apparence, fond de l'Accueil, matières, rubriques et services liés.

use crate::{
    live::Removal,
    shell::{Shell, name_and_class, section_icon},
    update::Progress,
};
use gpui::{prelude::*, *};
use papillon_core::{
    account::ServiceKind,
    color::{GRADIENT_PALETTE, Rgb, SUBJECT_COLORS},
    model::Section,
    settings::{Accent, FontChoice, GradeScale, ThemeMode, Wallpaper},
};
use papillon_services::groq;
use papillon_ui::{
    BOLD, MEDIUM, SEMIBOLD, Theme, assets::icon, card, cover, hsla, pill, pressable, switch, text, text_field, title,
};
use std::time::{SystemTime, UNIX_EPOCH};

const EMOJIS: [&str; 20] = [
    "🧮", "📚", "🌍", "🇬🇧", "🧪", "🧬", "📊", "🏃", "🎨", "🎵", "💻", "📐", "🏛️", "🇪🇸", "🇩🇪", "🇮🇹", "🔭", "🧠", "✏️",
    "📘",
];
const MAX_GRADIENT_COLORS: usize = 5;

fn seed() -> u32 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.subsec_nanos() ^ d.as_secs() as u32).unwrap_or(1)
}

/// Deux à quatre couleurs différentes de la palette.
pub fn random_colors(seed: u32) -> Vec<Rgb> {
    let len = GRADIENT_PALETTE.len();
    let (start, count) = (seed as usize % len, 2 + (seed >> 8) as usize % 3);
    // 5 et 12 sont premiers entre eux : aucun doublon
    (0..count).map(|i| GRADIENT_PALETTE[(start + i * 5) % len]).collect()
}

pub fn render(shell: &mut Shell, t: &Theme, cx: &mut Context<Shell>) -> impl IntoElement {
    div()
        .p(px(10.0))
        .max_w(px(960.0))
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(title("Réglages"))
        .child(wallpaper(shell, t, cx))
        .child(appearance(shell, t, cx))
        .child(subjects(shell, t, cx))
        .child(sections(shell, t, cx))
        .child(account(shell, t, cx))
        .child(menu(shell, t, cx))
        .child(updates(shell, t, cx))
        .child(about(t))
}

fn group(heading: &str, hint: &str, t: &Theme) -> Div {
    card(t, 25.0).p(px(20.0)).flex().flex_col().gap(px(14.0)).child(
        div()
            .child(text(21.0, BOLD).line_height(px(28.0)).child(heading.to_owned()))
            .child(text(15.0, MEDIUM).text_color(t.secondary).child(hint.to_owned())),
    )
}

fn label(value: &'static str) -> Div {
    text(17.0, SEMIBOLD).line_height(px(24.0)).child(value)
}

fn wrap() -> Div {
    div().flex().flex_wrap().items_center().gap(px(8.0))
}

/// Pastille de couleur à choisir.
fn swatch(id: String, name: String, color: Rgb, on: bool, t: &Theme) -> Stateful<Div> {
    let ink = if color.contrast(Rgb::WHITE) >= 3.0 { Rgb::WHITE } else { Rgb::BLACK };
    pressable(SharedString::from(id), name, t)
        .aria_selected(on)
        .size(px(44.0))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(hsla(color))
        .border_1()
        .border_color(t.line)
        .hover(|s| s.opacity(0.85))
        .when(on, |el| el.child(icon("check", 24.0, ink)))
}

fn wallpaper(shell: &mut Shell, t: &Theme, cx: &mut Context<Shell>) -> Div {
    let current = shell.state.account_settings().wallpaper;
    let set = |w: Wallpaper| {
        cx.listener(move |this: &mut Shell, _: &ClickEvent, _, cx| {
            let w = w.clone();
            this.change(cx, |s| s.account_settings_mut().wallpaper = w);
        })
    };
    let landscape = matches!(current, Wallpaper::Landscape);
    let gradient = matches!(current, Wallpaper::Gradient { .. });
    let image = matches!(current, Wallpaper::Image { .. });
    let hint = format!("Propre au compte de {}.", shell.state.account().first_name);
    let panel = group("Fond de l'accueil", &hint, t).child(
        wrap()
            .child(pill("fond-paysage", Some("sun"), "Paysage animé", landscape, t).on_click(set(Wallpaper::Landscape)))
            .child(pill("fond-degrade", Some("palette"), "Dégradé", gradient, t).on_click(cx.listener(
                |this, _, _, cx| {
                    let seed = seed();
                    this.change(cx, |s| {
                        if !matches!(s.account_settings().wallpaper, Wallpaper::Gradient { .. }) {
                            s.account_settings_mut().wallpaper =
                                Wallpaper::Gradient { colors: random_colors(seed), seed };
                        }
                    });
                },
            )))
            .child(
                pill("fond-image", Some("gallery"), if image { "Changer d'image" } else { "Mon image" }, image, t)
                    .on_click(cx.listener(|this, _, _, cx| choose_image(this, cx))),
            ),
    );
    let Wallpaper::Gradient { colors, seed: current_seed } = current else { return panel };
    let preview = shell.mesh(&colors, current_seed);
    panel.child(cover(preview, 20.0, t.item).h(px(150.0)).flex_none()).child(
        wrap()
            .children(GRADIENT_PALETTE.into_iter().map(|c| {
                let on = colors.contains(&c);
                swatch(format!("degrade-{c:?}"), format!("Couleur {c:?}"), c, on, t).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.change(cx, |s| {
                            if let Wallpaper::Gradient { colors, .. } = &mut s.account_settings_mut().wallpaper {
                                toggle_color(colors, c);
                            }
                        });
                    },
                ))
            }))
            .child(pill("hasard", Some("sparkles"), "Au hasard", false, t).on_click(cx.listener(|this, _, _, cx| {
                let seed = seed();
                this.change(cx, |s| {
                    s.account_settings_mut().wallpaper = Wallpaper::Gradient { colors: random_colors(seed), seed };
                });
            }))),
    )
}

/// Ajoute ou retire une couleur, en gardant entre une et cinq couleurs.
pub fn toggle_color(colors: &mut Vec<Rgb>, color: Rgb) {
    match colors.iter().position(|c| *c == color) {
        Some(i) if colors.len() > 1 => {
            colors.remove(i);
        }
        Some(_) => {}
        None => {
            if colors.len() == MAX_GRADIENT_COLORS {
                colors.remove(0);
            }
            colors.push(color);
        }
    }
}

fn choose_image(shell: &Shell, cx: &mut Context<Shell>) {
    shell.pick_image(cx, |this, path, cx| {
        this.change(cx, |s| s.account_settings_mut().wallpaper = Wallpaper::Image { path });
    });
}

fn appearance(shell: &Shell, t: &Theme, cx: &mut Context<Shell>) -> Div {
    let s = &shell.state.settings;
    let modes = [
        (ThemeMode::Auto, "color-theme", "Automatique"),
        (ThemeMode::Light, "sun", "Clair"),
        (ThemeMode::Dark, "moon", "Sombre"),
    ];
    group("Apparence", "Pour toute l'appli.", t)
        .child(label("Couleur principale"))
        .child(wrap().children(Accent::ALL.into_iter().map(|a| {
            swatch(format!("couleur-{a:?}"), a.label().into(), a.color(), s.accent == a, t)
                .on_click(cx.listener(move |this, _, _, cx| this.change(cx, |s| s.settings.accent = a)))
        })))
        .child(label("Thème"))
        .child(wrap().children(modes.into_iter().map(|(mode, name, label)| {
            pill(SharedString::from(format!("theme-{mode:?}")), Some(name), label, s.theme == mode, t)
                .on_click(cx.listener(move |this, _, _, cx| this.change(cx, |s| s.settings.theme = mode)))
        })))
        .child(label("Police"))
        .child(wrap().children(FontChoice::ALL.into_iter().map(|f| {
            pill(SharedString::from(format!("police-{f:?}")), None, f.family(), s.font == f, t)
                .font_family(f.family())
                .on_click(cx.listener(move |this, _, _, cx| this.change(cx, |s| s.settings.font = f)))
        })))
        .child(label("Barème des notes"))
        .child(wrap().children(GradeScale::ALL.into_iter().map(|g| {
            pill(SharedString::from(format!("bareme-{g:?}")), None, g.suffix(), s.grade_scale == g, t)
                .on_click(cx.listener(move |this, _, _, cx| this.change(cx, |s| s.settings.grade_scale = g)))
        })))
        .child(
            toggle_row("Animations réduites", "Coupe les mouvements décoratifs.", "animations", s.reduce_motion, t)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.change(cx, |s| s.settings.reduce_motion = !s.settings.reduce_motion);
                })),
        )
}

fn toggle_row(name: &'static str, hint: &'static str, id: &'static str, on: bool, t: &Theme) -> ToggleRow {
    ToggleRow { name, hint, switch: switch(id, name, on, t), secondary: t.secondary }
}

/// Réglage avec un interrupteur à droite.
struct ToggleRow {
    name: &'static str,
    hint: &'static str,
    switch: Stateful<Div>,
    secondary: Hsla,
}

impl ToggleRow {
    fn on_click(self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Div {
        div()
            .flex()
            .items_center()
            .gap(px(14.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(label(self.name))
                    .child(text(15.0, MEDIUM).text_color(self.secondary).child(self.hint)),
            )
            .child(self.switch.on_click(f))
    }
}

fn subjects(shell: &Shell, t: &Theme, cx: &mut Context<Shell>) -> Div {
    let edited = shell.edited_subject.as_deref();
    let list = shell.state.data.subjects.iter().map(|s| shell.state.subject(&s.id));
    let panel = group("Matières", "Choisis une matière pour changer son nom, sa couleur et son emoji.", t).child(
        wrap().children(list.map(|s| {
            let id = s.id.clone();
            let on = edited == Some(id.as_str());
            pill(SharedString::from(format!("modifier-{id}")), None, format!("{} {}", s.emoji, s.name), on, t).on_click(
                cx.listener(move |this, _, _, cx| {
                    let next = (this.edited_subject.as_ref() != Some(&id)).then(|| id.clone());
                    this.edit_subject(next, cx);
                }),
            )
        })),
    );
    let Some(id) = edited.map(str::to_owned) else { return panel };
    let subject = shell.state.subject(&id);
    let (for_color, for_emoji, for_reset) = (id.clone(), id.clone(), id);
    panel
        .child(div().max_w(px(420.0)).child(text_field(&shell.rename, t, cx)))
        .child(label("Couleur"))
        .child(wrap().children(SUBJECT_COLORS.into_iter().map(|c| {
            let id = for_color.clone();
            swatch(format!("matiere-{c:?}"), format!("Couleur {c:?}"), c, subject.color == c, t).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.change(cx, |s| {
                        s.account_settings_mut().subjects.entry(id.clone()).or_default().color = Some(c);
                    });
                },
            ))
        })))
        .child(label("Emoji"))
        .child(wrap().children(EMOJIS.into_iter().map(|e| {
            let id = for_emoji.clone();
            let soft = t.soft;
            pressable(SharedString::from(format!("emoji-{e}")), e, t)
                .size(px(44.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(14.0))
                .text_size(px(24.0))
                .hover(move |s| s.bg(soft))
                .when(subject.emoji == e, |el| el.bg(t.soft).border_2().border_color(hsla(t.accent_text)))
                .child(e)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.change(cx, |s| {
                        s.account_settings_mut().subjects.entry(id.clone()).or_default().emoji = Some(e.into());
                    });
                }))
        })))
        .child(div().flex().child(pill("retablir", None, "Rétablir cette matière", false, t).on_click(cx.listener(
            move |this, _, _, cx| {
                this.change(cx, |s| {
                    s.account_settings_mut().subjects.remove(&for_reset);
                });
                this.edit_subject(Some(for_reset.clone()), cx);
            },
        ))))
}

fn sections(shell: &Shell, t: &Theme, cx: &mut Context<Shell>) -> Div {
    let visible = shell.state.visible_sections();
    let list = shell.state.available_sections().iter().copied().filter(|s| *s != Section::Home);
    group("Rubriques", "Les rubriques décochées disparaissent de la barre latérale et de l'accueil.", t).child(
        wrap().children(list.map(|s| {
            let on = visible.contains(&s);
            let name = if on { section_icon(s).0 } else { "eye-off" };
            pill(SharedString::from(format!("rubrique-{s:?}")), Some(name), s.label(), on, t)
                .on_click(cx.listener(move |this, _, _, cx| this.change(cx, |st| st.toggle_section(s))))
        })),
    )
}

fn account(shell: &Shell, t: &Theme, cx: &mut Context<Shell>) -> Div {
    let account = shell.state.account();
    let settings = shell.state.account_settings();
    let (hide, photo) = (settings.hide_name, settings.photo.is_some());
    group("Compte et services", "Chaque compte a ses propres services, dont sa cantine s'il en a une.", t)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(12.0))
                .child(shell.avatar(account, 72.0, t))
                .child(name_and_class(&account.first_name, &format!("{}, {}", account.class_name, account.school), t))
                .child(
                    pill(
                        "choisir-photo",
                        Some("camera"),
                        if photo { "Changer la photo" } else { "Ajouter une photo" },
                        false,
                        t,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.choose_photo(cx))),
                )
                .when(photo, |el| {
                    let id = account.id.clone();
                    el.child(
                        pill("retirer-photo", None, "Retirer", false, t)
                            .on_click(cx.listener(move |this, _, _, cx| this.replace_photo(&id, None, cx))),
                    )
                }),
        )
        .children(account.services.iter().map(|s| {
            let (name, kind) = if s.kind.is_canteen() { ("cutlery", "Cantine") } else { ("calendar", "Vie scolaire") };
            let (removal, id) = (Removal::Service(s.id.clone()), account.id.clone());
            let service = s.kind;
            let connectable = matches!(service, ServiceKind::Pronote | ServiceKind::Alise);
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(12.0))
                .p(px(14.0))
                .rounded(px(20.0))
                .bg(t.soft)
                .child(icon(name, 24.0, t.accent_text))
                .child(
                    div()
                        .flex_1()
                        .child(text(17.0, SEMIBOLD).child(s.kind.label()))
                        .child(text(15.0, MEDIUM).text_color(t.secondary).child(kind)),
                )
                .when(connectable, |el| {
                    el.child(
                        pill(SharedString::from(format!("relier-{}", s.id)), None, "Reconnecter", false, t)
                            .on_click(cx.listener(move |this, _, _, cx| this.connect(service, Some(id.clone()), cx))),
                    )
                    .child(remove_button(shell, removal, "Retirer", t, cx))
                })
        }))
        .child(
            wrap()
                .when(!shell.state.is_demo() && !account.services.iter().any(|s| s.kind.is_canteen()), |el| {
                    let id = account.id.clone();
                    el.child(pill("ajouter-cantine", Some("cutlery"), "Ajouter ma cantine (Alise)", true, t).on_click(
                        cx.listener(move |this, _, _, cx| this.connect(ServiceKind::Alise, Some(id.clone()), cx)),
                    ))
                })
                .child(
                    pill("nouveau-compte", Some("plus"), "Ajouter un compte", false, t)
                        .on_click(cx.listener(|this, _, _, cx| this.connect(ServiceKind::Pronote, None, cx))),
                )
                .child(remove_button(shell, Removal::Account(account.id.clone()), "Retirer ce compte", t, cx)),
        )
        .when(shell.state.service(ServiceKind::Alise).is_some(), |el| {
            el.child(div().child(label("Alise sur ton téléphone")).child(
                text(15.0, MEDIUM).line_height(px(21.0)).text_color(t.secondary).child(
                    "L'appli mobile Papillon demande un identifiant et un mot de passe Alise. En passant par l'ENT, \
                         Alise n'en donne aucun : demande-les à l'intendance de ton établissement.",
                ),
            ))
        })
        .child(toggle_row("Masquer mon prénom", "L'accueil dira simplement « Bonjour ».", "prenom", hide, t).on_click(
            cx.listener(|this, _, _, cx| {
                this.change(cx, |s| {
                    let account = s.account_settings_mut();
                    account.hide_name = !account.hide_name;
                });
            }),
        ))
}

/// Bouton qui demande un deuxième clic avant de retirer quoi que ce soit.
fn remove_button(
    shell: &Shell,
    removal: Removal,
    label: &'static str,
    t: &Theme,
    cx: &mut Context<Shell>,
) -> Stateful<Div> {
    let sure = shell.removal.as_ref() == Some(&removal);
    let label = if sure { "Confirmer : tout sera effacé ici" } else { label };
    pill(SharedString::from(format!("retirer-{removal:?}")), Some("trash"), label, sure, t)
        .on_click(cx.listener(move |this, _, _, cx| this.remove(removal.clone(), cx)))
}

/// Lien vers le menu que l'établissement publie sur son site.
fn menu(shell: &Shell, t: &Theme, cx: &mut Context<Shell>) -> Div {
    let known = shell.state.account_settings().menu_page.is_some();
    group(
        "Menu de la cantine",
        "Ton établissement le met sur son site ? Colle l'adresse de la page : Papillon y cherche le PDF ou l'image de la semaine.",
        t,
    )
    .child(div().max_w(px(620.0)).child(text_field(&shell.menu_page, t, cx)))
    .child(
        wrap()
            .child(
                pill("garder-menu", Some("check"), "Enregistrer", true, t)
                    .on_click(cx.listener(|this, _, _, cx| this.save_menu_page(cx))),
            )
            .when(known, |el| {
                el.child(pill("retirer-menu", None, "Retirer", false, t).on_click(cx.listener(|this, _, _, cx| {
                    this.menu_page.update(cx, |f, cx| f.set_text("", cx));
                    this.save_menu_page(cx);
                })))
            }),
    )
    .child(reading(shell, t, cx))
}

/// Lecture des images du menu, avec la clé Groq de l'utilisateur.
fn reading(shell: &Shell, t: &Theme, cx: &mut Context<Shell>) -> Div {
    let on = shell.state.settings.read_menu;
    let (name, detail) = if on {
        ("Lecture des images activée", "L'image du menu est envoyée à Groq, qui la recopie. Rien d'autre n'est envoyé.")
    } else {
        (
            "Le menu est une image ?",
            "Avec une clé Groq gratuite, Papillon la lit et affiche les plats dans la page Menu. \
             Seule l'image du menu est envoyée à Groq. Ta clé reste dans le trousseau de ton ordinateur.",
        )
    };
    let buttons = if on {
        wrap().child(
            pill("retirer-groq", Some("trash"), "Retirer la clé", false, t)
                .on_click(cx.listener(|this, _, _, cx| this.remove_groq_key(cx))),
        )
    } else {
        wrap()
            .child(
                pill("garder-groq", Some("check"), "Activer la lecture", true, t)
                    .on_click(cx.listener(|this, _, _, cx| this.save_groq_key(cx))),
            )
            .child(
                pill("creer-groq", Some("link"), "Créer une clé", false, t)
                    .on_click(|_, _, cx| cx.open_url(groq::KEYS)),
            )
    };
    div()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(
            div()
                .child(text(17.0, SEMIBOLD).child(name))
                .child(text(15.0, MEDIUM).text_color(t.secondary).child(detail)),
        )
        .when(!on, |el| el.child(div().max_w(px(620.0)).child(text_field(&shell.groq_key, t, cx))))
        .child(buttons)
}

fn updates(shell: &Shell, t: &Theme, cx: &mut Context<Shell>) -> Div {
    let hint = match &shell.progress {
        Progress::Checked(text) | Progress::Failed(text) => text.to_string(),
        Progress::Checking => "Recherche…".to_owned(),
        Progress::Idle | Progress::Working(_) => {
            concat!("Tu as la version ", env!("CARGO_PKG_VERSION"), ".").to_owned()
        }
    };
    let name = "Mettre à jour à l'ouverture";
    let detail = "Une nouvelle version s'installe au lancement, puis Papillon se rouvre. \
                  Avec un paquet Linux ou sur Mac, Papillon te prévient seulement.";
    group("Mises à jour", &hint, t)
        .child(toggle_row(name, detail, "maj-auto", shell.state.settings.auto_update, t).on_click(
            cx.listener(|this, _, _, cx| this.change(cx, |s| s.settings.auto_update = !s.settings.auto_update)),
        ))
        .child(
            wrap().children(shell.update_button("maj-reglages", t, cx)).child(
                pill("chercher-maj", None, "Chercher maintenant", false, t)
                    .on_click(cx.listener(|this, _, _, cx| this.check_update(true, cx))),
            ),
        )
}

fn about(t: &Theme) -> Div {
    group(
        "À propos",
        concat!(
            "Version ",
            env!("CARGO_PKG_VERSION"),
            ", faite par ",
            env!("CARGO_PKG_AUTHORS"),
            ", sous licence GPL-3.0."
        ),
        t,
    )
    .child(text(15.0, MEDIUM).child(
        "Version PC non officielle, d'après Papillon, l'appli scolaire libre. \
             Tes données restent sur cet ordinateur : Papillon PC ne parle qu'à Pronote, à Alise, à ton ENT \
             et au site de ton établissement si tu y as relié le menu. \
             Si tu actives la lecture du menu, son image est envoyée à Groq. \
             À l'ouverture, il demande aussi à GitHub s'il existe une nouvelle version. \
             La lecture de Pronote vient des projets libellule et pawnote-lts.",
    ))
}
