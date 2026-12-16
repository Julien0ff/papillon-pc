//! Deux élèves fictifs, pour faire tourner toute l'interface sans compte.

use crate::{SchoolService, ServiceError};
use chrono::{Datelike, Days, NaiveDate, NaiveTime, TimeDelta};
use papillon_core::{
    account::{Account, ServiceKind, ServiceLink},
    color::Rgb,
    dates,
    model::*,
};
use std::collections::BTreeMap;

const CAMILLE: &str = "demo-camille";
const NOE: &str = "demo-noe";

pub fn accounts() -> Vec<Account> {
    let account =
        |id: &str, first: &str, last: &str, class: &str, school: &str, services: &[(&str, ServiceKind)]| Account {
            id: id.into(),
            first_name: first.into(),
            last_name: last.into(),
            class_name: class.into(),
            school: school.into(),
            services: services.iter().map(|(id, kind)| ServiceLink { id: (*id).into(), kind: *kind }).collect(),
        };
    vec![
        account(
            "camille",
            "Camille",
            "Exemple",
            "Première 3",
            "Lycée de démonstration",
            &[(CAMILLE, ServiceKind::Demo), ("demo-cantine", ServiceKind::DemoCanteen)],
        ),
        account("noe", "Noé", "Exemple", "4e B", "Collège de démonstration", &[(NOE, ServiceKind::Demo)]),
    ]
}

/// (clé, nom, prof, salle, emoji, couleur)
type SubjectRow = (&'static str, &'static str, &'static str, &'static str, &'static str, u32);
/// (clé, début, fin, annulé)
type CourseRow = (&'static str, f32, f32, bool);
/// (clé, intitulé, note, barème, coefficient, moyenne de classe, jours avant aujourd'hui)
type GradeRow = (&'static str, &'static str, f64, f64, f64, f64, u64);

const SUBJECTS: [SubjectRow; 8] = [
    ("ma", "Mathématiques", "Mme Lefèvre", "B 204", "🧮", 0x3568D4),
    ("fr", "Français", "M. Dubois", "A 112", "📚", 0xD94B64),
    ("hg", "Histoire-Géo", "Mme Bernard", "C 018", "🌍", 0xE29035),
    ("an", "Anglais", "Mme Martin", "B 106", "🇬🇧", 0x8E5AC7),
    ("ph", "Physique-Chimie", "M. Robert", "Labo 2", "🧪", 0x24A17A),
    ("sv", "SVT", "Mme Moreau", "Labo 4", "🧬", 0x4A9B4F),
    ("se", "SES", "M. Petit", "C 202", "📊", 0xB4772D),
    ("ep", "EPS", "Mme Roux", "Gymnase", "🏃", 0xE05D34),
];

const CAMILLE_WEEK: [&[CourseRow]; 5] = [
    &[("ma", 8., 10., false), ("fr", 10., 12., false), ("an", 13., 14., false), ("hg", 14., 16., false)],
    &[
        ("ph", 8., 9., false),
        ("fr", 9., 10., false),
        ("ma", 10., 11., false),
        ("hg", 11., 12., false),
        ("sv", 13.5, 15., false),
        ("an", 15., 16., false),
    ],
    &[("ep", 8., 10., false), ("se", 11., 12., false), ("an", 14., 15., false), ("hg", 16., 17., false)],
    &[
        ("an", 8., 9., false),
        ("ma", 9., 11., false),
        ("ph", 11., 12., false),
        ("fr", 14., 15., false),
        ("se", 15., 17., false),
    ],
    &[
        ("hg", 8., 9., false),
        ("sv", 9., 10., true),
        ("fr", 10., 12., false),
        ("ph", 13., 15., false),
        ("ma", 15., 16., false),
    ],
];

const NOE_WEEK: [&[CourseRow]; 5] = [
    &[("fr", 8.5, 10., false), ("sv", 10., 11.5, false), ("ma", 13.5, 15., false)],
    &[("an", 8., 9., false), ("hg", 9., 11., false), ("ep", 14., 16., false)],
    &[("ma", 9., 10., false), ("ph", 10., 11.5, false)],
    &[("fr", 8., 10., false), ("an", 10., 11., true), ("hg", 13., 14., false), ("ma", 14., 15.5, false)],
    &[("ep", 8., 10., false), ("ph", 10., 12., false), ("fr", 13.5, 14.5, false)],
];

const CAMILLE_GRADES: &[GradeRow] = &[
    ("ma", "Calcul littéral", 13.5, 20., 1., 11.2, 78),
    ("fr", "Dictée", 11., 20., 1., 11.9, 74),
    ("hg", "Croquis", 13., 20., 1., 12.4, 70),
    ("ph", "Interrogation", 12.5, 20., 0.5, 11.8, 64),
    ("an", "Compréhension écrite", 15.5, 20., 1., 13.1, 60),
    ("se", "Le marché", 13., 20., 1., 11.6, 52),
    ("ma", "Second degré", 15.5, 20., 2., 10.9, 46),
    ("sv", "Schéma bilan", 14.5, 20., 1., 12.7, 40),
    ("ep", "Escalade", 17., 20., 1., 14.8, 34),
    ("hg", "La Révolution", 15., 20., 2., 12.2, 27),
    ("ph", "TP optique", 7.5, 10., 1., 6.4, 21),
    ("se", "La monnaie", 13.5, 20., 1., 12.1, 16),
    ("sv", "TP géologie", 15., 20., 1., 13.2, 9),
    ("fr", "Commentaire de texte", 12., 20., 1., 10.8, 7),
    ("ma", "Contrôle, fonctions", 16., 20., 2., 11.5, 4),
    ("an", "Expression orale", 17.5, 20., 1., 13.9, 1),
];

const NOE_GRADES: &[GradeRow] = &[
    ("ma", "Fractions", 9.5, 20., 1., 11.4, 60),
    ("an", "Vocabulaire", 8., 10., 1., 6.9, 51),
    ("fr", "Rédaction", 13., 20., 2., 12.2, 38),
    ("sv", "Les volcans", 16., 20., 1., 13.5, 30),
    ("hg", "Carte de l'Europe", 14., 20., 1., 12.8, 18),
    ("ma", "Théorème de Pythagore", 14.5, 20., 2., 11.7, 6),
    ("ep", "Relais", 18., 20., 1., 15.1, 2),
];

pub struct DemoSchool {
    id: String,
}

impl DemoSchool {
    pub fn new(id: &str) -> Self {
        Self { id: id.to_owned() }
    }
}

/// Lundi de la semaine en cours, ou de la suivante pendant le week-end.
fn monday(today: NaiveDate) -> NaiveDate {
    let week = today - Days::new(today.weekday().num_days_from_monday() as u64);
    if today.weekday().num_days_from_monday() >= 5 { week + Days::new(7) } else { week }
}

impl SchoolService for DemoSchool {
    fn kind(&self) -> ServiceKind {
        ServiceKind::Demo
    }

    fn sections(&self) -> &[Section] {
        use Section::*;
        &[Courses, Tasks, Grades, Messages, Absences, News]
    }

    fn load(&self, today: NaiveDate) -> Result<SchoolData, ServiceError> {
        let noe = self.id == NOE;
        let id = |kind: &str, n: &str| format!("{}/{kind}/{n}", self.id);
        let subject_id = |key: &str| id("matiere", key);
        let week = if noe { &NOE_WEEK } else { &CAMILLE_WEEK };
        let grades = if noe { NOE_GRADES } else { CAMILLE_GRADES };

        let subjects = SUBJECTS
            .iter()
            .filter(|s| !noe || s.0 != "se")
            .map(|s| Subject { id: subject_id(s.0), name: s.1.into(), emoji: s.4.into(), color: Rgb(s.5) })
            .collect();

        let mut courses = Vec::new();
        for offset in -2i64..=3 {
            for (d, rows) in week.iter().enumerate() {
                let date = monday(today) + TimeDelta::days(offset * 7 + d as i64);
                for &(key, from, to, canceled) in *rows {
                    let at = |h: f32| date.and_time(NaiveTime::MIN) + TimeDelta::minutes((h * 60.) as i64);
                    let subject = SUBJECTS.iter().find(|s| s.0 == key).expect("matière de démonstration");
                    courses.push(Course {
                        id: id("cours", &format!("{date}-{from}")),
                        subject_id: subject_id(key),
                        start: at(from),
                        end: at(to),
                        room: subject.3.into(),
                        teacher: subject.2.into(),
                        // Une seule annulation, cette semaine
                        status: if canceled && offset == 0 { CourseStatus::Canceled } else { CourseStatus::Normal },
                    });
                }
            }
        }

        let tasks: &[(&str, &str, u64, bool)] = if noe {
            &[
                ("ma", "Exercices 12 et 13, page 64", 1, false),
                ("an", "Apprendre les verbes irréguliers", 2, false),
                ("fr", "Finir la rédaction sur le fantastique", 4, true),
            ]
        } else {
            &[
                ("ma", "Exercices 42 à 47, page 128", 2, false),
                ("fr", "Lire les chapitres 6 et 7 de Germinal", 2, true),
                (
                    "sv",
                    "Finir le schéma de la subduction commencé en classe, puis répondre aux questions 1 à 5 de la page \
                     94. Pour la question 4, utilisez le document 3 et citez au moins deux arguments. Apportez aussi la \
                     fiche méthode : on s'en servira pour préparer l'évaluation de la semaine prochaine.",
                    1,
                    false,
                ),
                ("an", "Vocabulaire « Living in London »", 2, false),
                (
                    "hg",
                    "Regarder la vidéo sur la Révolution française (https://exemple.fr/revolution) et noter trois dates",
                    3,
                    false,
                ),
                // Le même devoir posté une deuxième fois, comme le font parfois les professeurs
                (
                    "hg",
                    "Regarder la vidéo sur la Révolution française (https://exemple.fr/revolution) et noter trois dates",
                    3,
                    false,
                ),
                ("ph", "Compte rendu du TP sur la réfraction", 3, false),
            ]
        };
        let homework = tasks
            .iter()
            .enumerate()
            .map(|(i, &(key, text, days, done))| Homework {
                id: id("tache", &i.to_string()),
                subject_id: subject_id(key),
                text: text.into(),
                due: today + Days::new(days),
                done,
                custom: false,
                files: match key {
                    "ph" => vec![
                        File { name: "Fiche TP réfraction.pdf".into(), url: None },
                        File { name: "Simulation en ligne".into(), url: Some("https://exemple.fr/refraction".into()) },
                    ],
                    _ => Vec::new(),
                },
            })
            .collect();

        let grades = grades
            .iter()
            .enumerate()
            .map(|(i, &(key, title, value, out_of, coefficient, class, days))| Grade {
                id: id("note", &i.to_string()),
                subject_id: subject_id(key),
                title: title.into(),
                date: today - Days::new(days),
                value: Some(value),
                out_of,
                coefficient,
                class_average: Some(class),
                bonus: false,
                optional: false,
            })
            .collect();

        let threads: &[ThreadRow] = if noe { NOE_THREADS } else { CAMILLE_THREADS };
        let messages = threads
            .iter()
            .enumerate()
            .map(|(i, &(title, who, when, unread, _))| Entry {
                id: id("message", &i.to_string()),
                title: title.into(),
                body: who.into(),
                trailing: when.into(),
                unread,
                ..Default::default()
            })
            .collect();
        let news: &[NewsRow] = if noe { &NEWS[3..] } else { &NEWS[..3] };
        let news = news
            .iter()
            .enumerate()
            .map(|(i, &(title, author, days, body))| Entry {
                id: id("actualite", &i.to_string()),
                title: title.into(),
                body: body.into(),
                trailing: dates::day_month(today - Days::new(days)),
                author: author.into(),
                unread: u64::from(i == 0),
                files: match title {
                    "Forum des métiers" => vec![File { name: "Plan du forum.pdf".into(), url: None }],
                    _ => Vec::new(),
                },
            })
            .collect();
        let entries = BTreeMap::from([(Section::Messages, messages), (Section::News, news)]);
        let absence = |kind, days: u64, hour: u32, minutes, justified, reason: &str| Absence {
            kind,
            reason: reason.into(),
            start: (today - Days::new(days)).and_hms_opt(hour, 0, 0).unwrap_or_default(),
            minutes,
            justified,
        };
        let absences = if noe {
            Vec::new()
        } else {
            vec![
                absence(AbsenceKind::Absence, 3, 14, 120, false, ""),
                absence(AbsenceKind::Delay, 8, 8, 10, true, "Transports"),
                absence(AbsenceKind::Absence, 19, 8, 120, true, "Rendez-vous médical"),
                absence(AbsenceKind::Delay, 26, 13, 5, false, ""),
                absence(AbsenceKind::Absence, 41, 8, 360, true, "Maladie"),
            ]
        };
        Ok(SchoolData { subjects, courses, homework, grades, entries, absences, ..Default::default() })
    }
}

/// Conversation d'exemple. Les messages du compte de démonstration ne partent nulle part.
pub fn conversation(entry: &Entry) -> Conversation {
    let all = CAMILLE_THREADS.iter().chain(NOE_THREADS);
    let messages = all.filter(|t| t.0 == entry.title && t.1 == entry.body).flat_map(|t| t.4).map(|&(me, text)| {
        Message { author: (!me).then(|| entry.body.clone()), text: text.into(), date: None, files: Vec::new() }
    });
    Conversation { messages: messages.collect(), reply: Some("Envoyer".into()) }
}

/// Professeurs à qui écrire depuis un compte de démonstration.
pub fn recipients() -> Vec<Recipient> {
    SUBJECTS.iter().map(|s| Recipient { kind: 3, name: s.2.into(), detail: s.1.into() }).collect()
}

/// (objet, personne, date, non lus, messages : de moi ?, texte)
type ThreadRow = (&'static str, &'static str, &'static str, u64, &'static [(bool, &'static str)]);

const CAMILLE_THREADS: &[ThreadRow] = &[
    (
        "Correction du contrôle",
        "Mme Lefèvre",
        "9:12",
        1,
        &[
            (
                false,
                "Bonjour,\nla correction du contrôle sur les fonctions est en ligne. Regardez surtout l'exercice 3, \
                     beaucoup ont confondu image et antécédent.",
            ),
            (true, "Bonjour Madame, merci ! Est-ce qu'on la reprend en classe jeudi ?"),
            (false, "Oui, la première demi-heure. Viens avec tes questions."),
        ],
    ),
    (
        "Compte rendu du TP",
        "M. Robert",
        "hier",
        0,
        &[(false, "Le compte rendu du TP sur la réfraction est à rendre cette semaine, un seul par binôme.")],
    ),
    ("Carnet à signer", "Vie scolaire", "lundi", 0, &[(false, "Pense à faire signer ton carnet avant vendredi.")]),
];
const NOE_THREADS: &[ThreadRow] =
    &[("Livre de lecture", "M. Dubois", "8:05", 1, &[(false, "Pense à apporter ton livre de lecture demain.")])];

/// (titre, auteur, jours avant aujourd'hui, texte)
type NewsRow = (&'static str, &'static str, u64, &'static str);

const NEWS: [NewsRow; 4] = [
    (
        "Vacances de Noël",
        "Mme Garnier, proviseure",
        1,
        "Les cours s'arrêtent vendredi après la dernière heure et reprennent début janvier, à l'horaire habituel.\n\n\
         Pensez à vider vos casiers : ils seront nettoyés pendant les vacances. Les livres du CDI peuvent être gardés \
         jusqu'à la rentrée.\n\nToute l'équipe du lycée vous souhaite de belles fêtes.",
    ),
    (
        "Forum des métiers",
        "M. Petit, SES",
        4,
        "Le forum des métiers aura lieu dans la grande salle. Les inscriptions se font auprès des professeurs \
         principaux, qui distribueront aussi la liste des intervenants.",
    ),
    ("Photo de classe", "Vie scolaire", 6, "Les commandes des photos de classe sont ouvertes."),
    ("Cross du collège", "Mme Roux, EPS", 1, "Le départ des 4e est à 10 h. Prévoyez une tenue chaude et une gourde."),
];

fn rows(list: &[(&str, &str, &str)]) -> Vec<Entry> {
    list.iter()
        .map(|(a, b, c)| Entry { title: (*a).into(), body: (*b).into(), trailing: (*c).into(), ..Default::default() })
        .collect()
}

pub struct DemoCanteen;

impl SchoolService for DemoCanteen {
    fn kind(&self) -> ServiceKind {
        ServiceKind::DemoCanteen
    }

    fn sections(&self) -> &[Section] {
        &[Section::Cards, Section::Menu]
    }

    fn load(&self, _today: NaiveDate) -> Result<SchoolData, ServiceError> {
        Ok(SchoolData {
            entries: BTreeMap::from([
                (Section::Cards, rows(&[("Carte de cantine", "Environ 3 repas restants", "14,20 €")])),
                (
                    Section::Menu,
                    rows(&[
                        ("Aujourd'hui", "Velouté de potiron, poulet rôti, clémentines", "Réservé"),
                        ("Demain", "Salade de lentilles, poisson, yaourt", "Réservé"),
                    ]),
                ),
            ]),
            ..Default::default()
        })
    }
}
