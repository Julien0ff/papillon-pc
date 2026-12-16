//! La fenêtre web elle-même.

use crate::{
    Outcome, Request, Service,
    steps::{Action, Steps},
};
use papillon_alise::{Pages, Web, https_host};
use std::{
    io::{self, BufRead, Read, Write},
    path::Path,
    thread,
};
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    window::WindowBuilder,
};
use wry::{NewWindowResponse, PageLoadEvent, WebContext, WebViewBuilder};

/// Sous Linux et macOS, la vue web utilise le moteur de Safari sans en porter le nom, et PRONOTE la refuse
/// au retour de l'ENT. Sous Windows, elle s'annonce comme Edge, que PRONOTE accepte.
#[cfg(not(windows))]
const USER_AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15";

enum Message {
    Open(String),
    Loaded(String),
    Page { url: String, body: String },
    Finish(Outcome),
}

/// Point d'entrée du processus lancé avec [`crate::ARGUMENT`]. Ne rend jamais la main.
pub fn show() -> ! {
    let outcome = match read_request() {
        Some(request) => match run(request) {
            Ok(never) => match never {},
            Err(error) => Outcome::Failed(format!("La fenêtre de connexion n'a pas pu s'ouvrir : {error}")),
        },
        None => Outcome::Failed("La fenêtre de connexion n'a pas reçu de demande.".into()),
    };
    finish(&outcome)
}

fn read_request() -> Option<Request> {
    let mut line = String::new();
    io::stdin().lock().read_line(&mut line).ok()?;
    serde_json::from_str(&line).ok()
}

fn finish(outcome: &Outcome) -> ! {
    if let Ok(json) = serde_json::to_string(outcome) {
        let mut out = io::stdout().lock();
        let _ = writeln!(out, "\n{json}");
        let _ = out.flush();
    }
    std::process::exit(0)
}

/// Dossier lisible par l'utilisateur seul : il contient la session de l'ENT.
fn private_folder(path: &Path) -> io::Result<()> {
    std::fs::create_dir_all(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

fn title(service: &Service, page: &str) -> String {
    let name = if *service == Service::Alise { "Alise" } else { "PRONOTE" };
    let site = https_host(page).map(|host| format!(" ({host})")).unwrap_or_default();
    format!("Connecte-toi à ton ENT, puis ouvre {name}{site}")
}

fn run(request: Request) -> Result<std::convert::Infallible, Box<dyn std::error::Error>> {
    let mut steps = Steps::new(&request.service, &request.start);
    if https_host(&steps.start).is_none() {
        return Err("l'adresse doit commencer par https://".into());
    }
    let events = EventLoopBuilder::<Message>::with_user_event().build();
    let window = WindowBuilder::new()
        .with_title(title(&request.service, &steps.start))
        .with_inner_size(LogicalSize::new(1100.0, 800.0))
        .build(&events)?;

    let proxy = events.create_proxy();
    // L'appli a fermé notre entrée, ou s'est arrêtée : la fenêtre n'a plus de raison d'être
    thread::spawn({
        let proxy = events.create_proxy();
        move || {
            let _ = io::stdin().lock().read_to_end(&mut Vec::new());
            let _ = proxy.send_event(Message::Finish(Outcome::Cancelled));
        }
    });

    if let Some(folder) = &request.keep_session {
        private_folder(folder)?;
    }
    let mut context = WebContext::new(request.keep_session.clone());
    let (loaded, opened, received) = (events.create_proxy(), events.create_proxy(), events.create_proxy());
    let mut builder = WebViewBuilder::new_with_web_context(&mut context)
        .with_incognito(request.keep_session.is_none())
        .with_url(&steps.start)
        .with_on_page_load_handler(move |event, url| {
            if matches!(event, PageLoadEvent::Finished) {
                let _ = loaded.send_event(Message::Loaded(url));
            }
        })
        .with_ipc_handler(move |message| {
            let url = message.uri().to_string();
            let _ = received.send_event(Message::Page { url, body: message.into_body() });
        })
        // Les portails ouvrent souvent leurs services dans un nouvel onglet : on reste dans la même fenêtre
        .with_new_window_req_handler(move |url, _| {
            let _ = opened.send_event(Message::Open(url));
            NewWindowResponse::Deny
        });
    #[cfg(not(windows))]
    {
        builder = builder.with_user_agent(USER_AGENT);
    }
    if let Some(script) = steps.before_content() {
        builder = builder.with_initialization_script(script);
    }
    #[cfg(target_os = "linux")]
    let view = {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        builder.build_gtk(window.default_vbox().ok_or("fenêtre sans contenu")?)?
    };
    #[cfg(not(target_os = "linux"))]
    let view = builder.build(&window)?;

    let mut checking = false;
    events.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        // Gardés en vie aussi longtemps que la vue
        let _ = (&window, &context);
        let action = match event {
            Event::UserEvent(Message::Open(url)) if https_host(&url).is_some() => Action::Load(url),
            Event::UserEvent(Message::Loaded(url)) => {
                window.set_title(&title(&request.service, &url));
                checking = false;
                steps.loaded(&url)
            }
            Event::UserEvent(Message::Page { url, body }) => steps.message(&url, &body),
            Event::UserEvent(Message::Finish(outcome)) => Action::Done(outcome),
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => Action::Done(Outcome::Cancelled),
            _ => Action::Nothing,
        };
        match action {
            Action::Nothing => {}
            Action::Load(url) => _ = view.load_url(&url),
            Action::Run(script) => _ = view.evaluate_script(&script),
            Action::Done(outcome) => finish(&outcome),
            Action::TryAlise(host) if !checking => {
                let cookies = view.cookies_for_url(&format!("https://{host}/")).unwrap_or_default();
                let Some(session) = cookies.iter().find(|c| c.name() == "PHPSESSID").map(|c| c.value().to_owned())
                else {
                    return;
                };
                checking = true;
                let proxy = proxy.clone();
                thread::spawn(move || {
                    // Une session pas encore ouverte est renvoyée vers l'accueil : on attend la page suivante
                    if Web.page(&host, "aliInformations.php", &session).is_ok() {
                        let _ = proxy.send_event(Message::Finish(Outcome::Alise { host, session }));
                    }
                });
            }
            Action::TryAlise(_) => {}
        }
    })
}
