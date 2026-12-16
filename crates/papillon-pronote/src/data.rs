//! Lecture des rubriques et conversion vers le modèle de Papillon.

use crate::{
    Client, PronoteError,
    value::{date, inner, list, text},
};
use chrono::{Datelike, Days, NaiveDate, NaiveDateTime, NaiveTime, TimeDelta};
use papillon_core::{
    color::{Rgb, SUBJECT_COLORS},
    dates,
    html::{hidden_links, plain},
    links,
    model::*,
};
use serde_json::{Value, json};

pub(crate) mod tab {
    pub const GRADES: u32 = 198;
    pub const HOMEWORK: u32 = 88;
    pub const TIMETABLE: u32 = 16;
    pub const NEWS: u32 = 8;
    pub const NOTEBOOK: u32 = 19;
    pub const MESSAGES: u32 = 131;
    pub const MENUS: u32 = 10;
}

/// Données lues. Une rubrique en panne n'empêche pas les autres.
#[derive(Debug, Default)]
pub struct Loaded {
    pub data: SchoolData,
    pub sections: Vec<Section>,
    pub problems: Vec<(Section, PronoteError)>,
}

/// (mot à chercher, nom, emoji, couleur). Le premier trouvé gagne.
const KNOWN: [(&str, &str, &str, u32); 34] = [
    ("enseignement scientifique", "Enseignement scientifique", "🔬", 0x26B290),
    ("sciences vie", "SVT", "🧬", 0x4A9B4F),
    ("sciences de la vie", "SVT", "🧬", 0x4A9B4F),
    ("s.v.t", "SVT", "🧬", 0x4A9B4F),
    ("svt", "SVT", "🧬", 0x4A9B4F),
    ("sciences econom", "SES", "📊", 0xB4772D),
    ("ses", "SES", "📊", 0xB4772D),
    ("numerique", "Numérique", "💻", 0x009EC5),
    ("informatique", "Informatique", "💻", 0x009EC5),
    ("nsi", "NSI", "💻", 0x009EC5),
    ("snt", "SNT", "💻", 0x009EC5),
    ("physique-chimie", "Physique-Chimie", "🧪", 0x24A17A),
    ("physique chimie", "Physique-Chimie", "🧪", 0x24A17A),
    ("education physique", "EPS", "🏃", 0xE05D34),
    ("eps", "EPS", "🏃", 0xE05D34),
    ("math", "Mathématiques", "🧮", 0x3568D4),
    ("francais", "Français", "📚", 0xD94B64),
    ("litterature", "Littérature", "📚", 0xD94B64),
    ("philo", "Philosophie", "🧠", 0x7600CA),
    ("moral", "EMC", "🏛️", 0x3A56D0),
    ("emc", "EMC", "🏛️", 0x3A56D0),
    ("geopolitique", "HGGSP", "🌍", 0xE8901C),
    ("hggsp", "HGGSP", "🌍", 0xE8901C),
    ("histoire", "Histoire-Géo", "🌍", 0xE29035),
    ("anglais", "Anglais", "🇬🇧", 0x8E5AC7),
    ("espagnol", "Espagnol", "🇪🇸", 0xDD6B00),
    ("allemand", "Allemand", "🇩🇪", 0xE8B048),
    ("italien", "Italien", "🇮🇹", 0x37BB12),
    ("latin", "Latin", "🏛️", 0xC50066),
    ("arts plastiques", "Arts plastiques", "🎨", 0xB300CA),
    ("musi", "Musique", "🎵", 0x962DD8),
    ("techno", "Technologie", "📐", 0x2DB9D8),
    ("orientation", "Orientation", "🔭", 0x007FDA),
    ("vie de classe", "Vie de classe", "📘", 0x26ABB2),
];

fn folded(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'à' | 'â' => 'a',
            'ç' => 'c',
            'î' | 'ï' => 'i',
            'ô' => 'o',
            'û' | 'ù' | 'ü' => 'u',
            '’' => '\'',
            c => c,
        })
        .collect()
}

/// « PROFESSEUR M. » devient « Professeur M. »
fn capitalized(s: &str) -> String {
    if s.chars().any(char::is_lowercase) {
        return s.to_owned();
    }
    let mut start = true;
    s.chars()
        .flat_map(|c| {
            let out: Vec<char> = if start { vec![c] } else { c.to_lowercase().collect() };
            start = !c.is_alphanumeric();
            out
        })
        .collect()
}

/// Les mêmes matières portent des identifiants différents d'une page à l'autre : seul le nom les relie.
pub fn subject_id(service: &str, name: &str) -> String {
    stable_id(service, "matiere", &[&folded(name.trim())])
}

fn subject(service: &str, name: &str) -> Subject {
    let id = subject_id(service, name);
    // « MATHÉMATIQUES > Écrit » : une sous-matière garde sa précision
    let (main, part) = name.split_once('>').map_or((name, None), |(a, b)| (a, Some(b.trim())));
    let words = folded(main);
    let known = KNOWN.iter().find(|(key, ..)| {
        // Un sigle doit être un mot entier : « ses » n'est pas dans « mes classes »
        if key.len() <= 5 && *key != "math" && *key != "musi" && *key != "philo" && *key != "latin" {
            words.split(|c: char| !c.is_alphanumeric() && c != '.').any(|w| w.trim_end_matches('.') == *key)
        } else {
            words.contains(key)
        }
    });
    if let Some((_, pretty, emoji, color)) = known {
        // « ANGLAIS LV1 » et « ANGLAIS EURO » restent deux matières distinctes
        const LEVELS: [&str; 8] = ["lv1", "lva", "lv2", "lvb", "euro", "expertes", "expert", "comp"];
        let levels = main.split_whitespace().filter(|w| LEVELS.contains(&&*folded(w)));
        let name = std::iter::once(*pretty).chain(levels).chain(part).collect::<Vec<_>>().join(" ");
        return Subject { id, name, emoji: (*emoji).into(), color: Rgb(*color) };
    }
    let lower = name.trim().to_lowercase();
    let mut letters = lower.chars();
    let pretty = letters.next().map(|c| c.to_uppercase().chain(letters).collect()).unwrap_or_default();
    let pick = id.bytes().map(usize::from).sum::<usize>() % SUBJECT_COLORS.len();
    Subject { id, name: pretty, emoji: "📘".into(), color: SUBJECT_COLORS[pick] }
}

/// Matières rencontrées, sans doublon.
struct Subjects<'a> {
    service: &'a str,
    list: Vec<Subject>,
}

impl Subjects<'_> {
    fn add(&mut self, name: &str) -> String {
        let new = subject(self.service, name);
        let id = new.id.clone();
        if !self.list.iter().any(|s| s.id == id) {
            self.list.push(new);
        }
        id
    }
}

/// Valeur d'une note. `None` : absent, dispensé, non noté.
fn mark(v: &Value) -> Option<f64> {
    let v = inner(v);
    if let Some(n) = v.as_f64() {
        return Some(n);
    }
    let s = v.as_str()?.trim();
    match s.split_once('|') {
        // Absent ou non rendu, compté zéro
        Some((_, "6" | "7")) => Some(0.0),
        Some(_) => None,
        None => s.replace(',', ".").parse().ok().filter(|n: &f64| n.is_finite()),
    }
}

/// « 11h30 »
fn ending(label: &str) -> Option<NaiveTime> {
    let (h, m) = label.trim().split_once(['h', 'H', ':'])?;
    NaiveTime::from_hms_opt(h.parse().ok()?, m.parse().unwrap_or(0), 0)
}

struct Hours<'a> {
    per_day: u64,
    endings: &'a [String],
}

fn courses(page: &Value, hours: &Hours, subjects: &mut Subjects) -> Vec<Course> {
    let mut courses: Vec<Course> = list(&page["ListeCours"])
        .iter()
        .filter_map(|item| {
            let start = date(&item["DateDuCours"])?;
            let end = date(&item["DateDuCoursFin"]).or_else(|| {
                let last = (item["place"].as_u64()? % hours.per_day + item["duree"].as_u64()?).checked_sub(1)?;
                Some(start.date().and_time(ending(hours.endings.get(last as usize)?)?))
            });
            let end = end.filter(|e| *e > start).unwrap_or(start + TimeDelta::hours(1));
            let labels = |kind: u64| -> Vec<String> {
                list(&item["ListeContenus"]).iter().filter(|c| c["G"] == kind).filter_map(|c| text(&c["L"])).collect()
            };
            let name = labels(16).into_iter().next().or_else(|| {
                let detention = item.get("estRetenue").is_some_and(|v| !v.is_null());
                let outing = item["estSortiePedagogique"] == true;
                let fallback = if detention {
                    "Retenue"
                } else if outing {
                    "Sortie"
                } else {
                    "Autre"
                };
                text(&item["motif"]).or_else(|| Some(fallback.into()))
            })?;
            let teachers: Vec<String> = labels(3).iter().chain(&labels(34)).map(|t| capitalized(t)).collect();
            let canceled = item["estAnnule"] == true;
            let edited = text(&item["Statut"]).is_some();
            Some(Course {
                id: stable_id(subjects.service, "cours", &[&start.to_string(), &end.to_string(), &folded(&name)]),
                subject_id: subjects.add(&name),
                start,
                end,
                room: labels(17).join(", "),
                teacher: teachers.join(", "),
                status: match (canceled, edited) {
                    (true, _) => CourseStatus::Canceled,
                    (_, true) => CourseStatus::Edited,
                    _ => CourseStatus::Normal,
                },
            })
        })
        .collect();
    // Un cours annulé puis remplacé apparaît deux fois : on garde celui qui a lieu
    let held: Vec<(NaiveDateTime, NaiveDateTime)> =
        courses.iter().filter(|c| !c.canceled()).map(|c| (c.start, c.end)).collect();
    courses.retain(|c| !c.canceled() || !held.iter().any(|(start, end)| c.start < *end && *start < c.end));
    courses.sort_by_key(|c| c.start);
    courses.dedup_by(|a, b| a.id == b.id);
    courses
}

/// Devoirs, avec ce que PRONOTE en dit pendant cette session.
fn homework<'a>(page: &'a Value, subjects: &mut Subjects) -> Vec<(Homework, &'a Value)> {
    let mut seen = std::collections::BTreeMap::<String, u32>::new();
    list(&page["ListeTravauxAFaire"])
        .iter()
        .filter_map(|item| {
            let name = text(&item["Matiere"]["V"]["L"])?;
            let html = inner(&item["descriptif"]).as_str().unwrap_or_default();
            let body = plain(html);
            let mut files = files(&item["ListePieceJointe"]);
            files.extend(hidden_links(html));
            let due = date(&item["PourLe"])?.date();
            let mut id = stable_id(subjects.service, "tache", &[&due.to_string(), &folded(&name), &body]);
            let copies = seen.entry(id.clone()).or_default();
            *copies += 1;
            if *copies > 1 {
                id += &format!("-{copies}");
            }
            let homework = Homework {
                id,
                subject_id: subjects.add(&name),
                text: match body.is_empty() {
                    false => body,
                    true if files.is_empty() => "Pas de consigne dans Pronote".into(),
                    true => "Voir la pièce jointe".into(),
                },
                due,
                done: item["TAFFait"] == true,
                custom: false,
                files,
            };
            Some((homework, item))
        })
        .collect()
}

fn grades(page: &Value, subjects: &mut Subjects) -> Vec<Grade> {
    let mut grades: Vec<Grade> = list(&page["listeDevoirs"])
        .iter()
        .filter_map(|item| {
            let name = text(&item["service"]["V"]["L"])?;
            let day = date(&item["date"])?.date();
            let title = text(&item["commentaire"]).unwrap_or_else(|| "Évaluation".into());
            let bonus = item["estBonus"] == true;
            Some(Grade {
                id: stable_id(
                    subjects.service,
                    "note",
                    &[&day.to_string(), &folded(&name), &title, &item["note"]["V"].to_string()],
                ),
                subject_id: subjects.add(&name),
                title,
                date: day,
                value: mark(&item["note"]),
                // Sans barème lisible, la note serait fausse : on l'écarte
                out_of: mark(&item["bareme"]).or_else(|| mark(&item["baremeParDefaut"])).filter(|n| *n > 0.0)?,
                coefficient: item["coefficient"].as_f64().or_else(|| mark(&item["coefficient"])).unwrap_or(1.0),
                class_average: mark(&item["moyenne"]),
                bonus,
                optional: item["estFacultatif"] == true && !bonus,
            })
        })
        .collect();
    grades.sort_by_key(|g| std::cmp::Reverse(g.date));
    grades
}

fn menus(page: &Value, today: NaiveDate) -> Vec<Entry> {
    let mut days: Vec<(NaiveDate, Entry)> = list(&page["ListeJours"])
        .iter()
        .filter_map(|day| {
            let when = date(&day["Date"])?.date();
            let meals = list(&day["ListeRepas"]);
            // Le midi d'abord : c'est le seul repas de la plupart des élèves
            let meal = meals.iter().find(|m| m["G"] == 0).or_else(|| meals.first())?;
            let food = list(&meal["ListePlats"]).iter().flat_map(|dish| list(&dish["ListeAliments"]));
            let body = food.filter_map(|f| text(&f["L"])).collect::<Vec<_>>().join(", ");
            let title = match (when - today).num_days() {
                0 => "Aujourd'hui".into(),
                1 => "Demain".into(),
                _ => dates::long(when),
            };
            (when >= today && !body.is_empty()).then(|| (when, Entry { title, body, ..Default::default() }))
        })
        .collect();
    days.sort_by_key(|(when, _)| *when);
    days.into_iter().map(|(_, entry)| entry).collect()
}

pub(crate) fn files(v: &Value) -> Vec<File> {
    attachments(v).into_iter().map(|(file, _)| file).collect()
}

/// Pièces jointes, avec leur identifiant de session.
pub(crate) fn attachments(v: &Value) -> Vec<(File, Option<String>)> {
    let read = |f: &Value| {
        let (name, address) = (text(&f["L"]), text(&f["url"]));
        // G = 1 : un fichier. Le reste est un lien, dont l'adresse est parfois le nom lui-même.
        let link = || address.as_deref().and_then(links::web_url).or_else(|| links::web_url(name.as_deref()?));
        let url = if f["G"] == 1 { None } else { link() };
        let name = name.clone().or_else(|| url.clone())?;
        Some((File { name, url }, text(&f["N"])))
    };
    list(v).iter().filter_map(read).collect()
}

/// Texte et pièces jointes d'une actualité. Vides si Pronote n'en a envoyé que le titre.
fn article(item: &Value) -> (String, Vec<File>) {
    let questions = list(&item["listeQuestions"]);
    let html: Vec<&str> = questions.iter().filter_map(|q| inner(&q["texte"]).as_str()).collect();
    let texts = html.iter().map(|h| plain(h)).filter(|t| !t.is_empty());
    let mut found: Vec<File> = questions.iter().flat_map(|q| files(&q["listePiecesJointes"])).collect();
    found.extend(html.iter().flat_map(|h| hidden_links(h)));
    (texts.collect::<Vec<_>>().join("\n\n"), found)
}

fn news<'a>(page: &'a Value, service: &str) -> Vec<(Entry, &'a Value)> {
    let mut items: Vec<(NaiveDateTime, Entry, &Value)> = list(&page["listeModesAff"])
        .iter()
        .flat_map(|mode| list(&mode["listeActualites"]))
        .filter_map(|item| {
            let when = date(&item["dateDebut"]).or_else(|| date(&item["dateCreation"]))?;
            let (body, files) = article(item);
            let author = text(&item["auteur"]).unwrap_or_default();
            let title = text(&item["L"]).unwrap_or_else(|| "Information".into());
            let entry = Entry {
                id: stable_id(service, "actualite", &[&when.to_string(), &title, &author]),
                title,
                body,
                trailing: dates::day_month(when.date()),
                author,
                unread: u64::from(item["lue"] == false),
                files,
            };
            Some((when, entry, item))
        })
        .collect();
    items.sort_by_key(|(when, ..)| std::cmp::Reverse(*when));
    items.dedup_by(|a, b| a.1.id == b.1.id);
    items.into_iter().map(|(_, entry, item)| (entry, item)).collect()
}

/// « 2h30 »
fn minutes(label: &str) -> Option<u32> {
    let (h, m) = label.trim().split_once(['h', 'H'])?;
    Some(h.trim().parse::<u32>().ok()? * 60 + m.trim().parse::<u32>().unwrap_or(0))
}

fn absences(page: &Value) -> Vec<Absence> {
    let mut items: Vec<Absence> = list(&page["listeAbsences"])
        .iter()
        .filter_map(|item| {
            let start =
                date(&item["dateDebut"]).or_else(|| date(&item["date"])).or_else(|| date(&item["dateDemande"]))?;
            let kind = match item["G"].as_u64()? {
                13 => AbsenceKind::Absence,
                14 => AbsenceKind::Delay,
                41 => AbsenceKind::Punishment,
                _ => return None,
            };
            let missed = match kind {
                AbsenceKind::Absence => text(&item["NbrHeures"]).and_then(|h| minutes(&h)),
                AbsenceKind::Delay => item["duree"].as_u64().and_then(|m| m.try_into().ok()),
                AbsenceKind::Punishment => None,
            };
            let mut reasons: Vec<String> = list(&item["listeMotifs"]).iter().filter_map(|m| text(&m["L"])).collect();
            if kind == AbsenceKind::Punishment {
                reasons.splice(0..0, text(&item["nature"]["V"]["L"]));
            }
            Some(Absence {
                kind,
                reason: reasons.join(", "),
                start,
                minutes: missed.unwrap_or(0),
                justified: kind == AbsenceKind::Punishment || item["justifie"] == true,
            })
        })
        .collect();
    items.sort_by_key(|a| std::cmp::Reverse(a.start));
    items
}

fn pronote_date(d: NaiveDate) -> Value {
    json!({ "_T": 7, "V": d.format("%-d/%-m/%Y 0:0:0").to_string() })
}

/// Une erreur qui touche toute la session : inutile d'essayer les autres rubriques.
fn fatal(error: &PronoteError) -> bool {
    use PronoteError::*;
    matches!(error, Credentials | SessionExpired | IpSuspended | Offline | Disabled)
}

impl Client {
    fn opened(&self, tab: u32) -> bool {
        // Liste vide : serveur qui ne l'annonce pas, on essaie tout
        self.student.tabs.is_empty() || self.student.tabs.contains(&u64::from(tab))
    }

    fn week_number(&self, day: NaiveDate) -> i64 {
        (day - self.first_monday).num_days().div_euclid(7) + 1
    }

    fn period(&self, tab: u32) -> Result<(Value, NaiveDate, NaiveDate), PronoteError> {
        let id = self.student.periods.get(&u64::from(tab)).and_then(|ids| ids.first());
        let period = id.and_then(|id| self.periods.iter().find(|p| p.id == *id));
        let p = period.ok_or(PronoteError::Protocol("période"))?;
        Ok((json!({ "N": p.id, "G": p.kind, "L": p.name }), p.start, p.end))
    }

    fn homework_page(&self, today: NaiveDate) -> Result<Value, PronoteError> {
        let week = self.week_number(today).max(1);
        let weeks = json!({ "domaine": { "_T": 8, "V": format!("[{week}..{}]", week + 4) } });
        self.session.call("PageCahierDeTexte", Some(tab::HOMEWORK), weeks)
    }

    fn news_page(&self) -> Result<Value, PronoteError> {
        self.session.call("PageActualites", Some(tab::NEWS), json!({ "modesAffActus": { "_T": 26, "V": "[0]" } }))
    }

    /// Contenu complet d'une actualité : depuis 2026, la liste n'en donne que le titre.
    fn news_item(&self, id: &str, service: &str) -> Result<Value, PronoteError> {
        let page = self.news_page()?;
        let found = news(&page, service).into_iter().find(|(entry, _)| entry.id == id);
        let (entry, item) = found.ok_or(PronoteError::ItemGone)?;
        if !entry.body.is_empty() || !entry.files.is_empty() {
            return Ok(item.clone());
        }
        let body = json!({ "genreRequeteActualite": 1, "modeAffActu": 0, "actualite": item });
        let mut answer = self.session.call("PageActualites", Some(tab::NEWS), body)?;
        let detail = answer["detailsActualite"].take();
        Ok(if detail.get("V").is_some() { inner(&detail).clone() } else { detail })
    }

    /// Texte et pièces jointes d'une actualité.
    pub fn article(&mut self, id: &str, service: &str) -> Result<(String, Vec<File>), PronoteError> {
        self.student()?;
        Ok(article(&self.news_item(id, service)?))
    }

    /// Télécharge une pièce jointe. `index` est sa place dans la liste montrée à l'utilisateur.
    pub fn file(
        &mut self,
        origin: &Origin,
        (index, name): (usize, &str),
        service: &str,
        today: NaiveDate,
    ) -> Result<Vec<u8>, PronoteError> {
        self.student()?;
        let found: Vec<(File, Option<String>)> = match origin {
            Origin::Homework(id) => {
                let page = self.homework_page(today)?;
                let items = homework(&page, &mut Subjects { service, list: Vec::new() });
                let item = items.into_iter().find(|(h, _)| h.id == *id).ok_or(PronoteError::ItemGone)?.1;
                attachments(&item["ListePieceJointe"])
            }
            Origin::News(id) => {
                let item = self.news_item(id, service)?;
                list(&item["listeQuestions"]).iter().flat_map(|q| attachments(&q["listePiecesJointes"])).collect()
            }
            Origin::Message(entry) => self.message_files(entry, service)?,
        };
        let named = |(file, _): &&(File, Option<String>)| file.name == name;
        // La place peut changer si un fichier a été ajouté entre-temps : le nom décide
        let file = found.get(index).filter(named).or_else(|| found.iter().find(named)).ok_or(PronoteError::ItemGone)?;
        self.session.download(file.1.as_deref().ok_or(PronoteError::Protocol("pièce jointe"))?, name)
    }

    /// Lit toutes les rubriques ouvertes par l'établissement.
    pub fn load(&mut self, service: &str, today: NaiveDate) -> Result<Loaded, PronoteError> {
        self.student()?;
        let monday = today - Days::new(today.weekday().num_days_from_monday().into());
        let (from, to) = (monday - Days::new(7), monday + Days::new(27));
        let mut subjects = Subjects { service, list: Vec::new() };
        let mut out = Loaded { sections: vec![Section::Home], ..Default::default() };

        let steps = [
            (Section::Courses, tab::TIMETABLE),
            (Section::Tasks, tab::HOMEWORK),
            (Section::Grades, tab::GRADES),
            (Section::Messages, tab::MESSAGES),
            (Section::Menu, tab::MENUS),
            (Section::Absences, tab::NOTEBOOK),
            (Section::News, tab::NEWS),
        ];
        for (section, tab) in steps {
            if !self.opened(tab) {
                continue;
            }
            out.sections.push(section);
            let result = self.load_section(section, tab, today, (from, to), &mut subjects, &mut out.data);
            match result {
                Ok(()) => {}
                // Page annoncée mais fermée à cet élève : la rubrique est retirée, sans alerte
                Err(PronoteError::AccessDenied) => _ = out.sections.pop(),
                Err(error) if fatal(&error) => return Err(error),
                Err(error) => out.problems.push((section, error)),
            }
        }
        out.data.subjects = subjects.list;
        Ok(out)
    }

    fn load_section(
        &self,
        section: Section,
        tab: u32,
        today: NaiveDate,
        (from, to): (NaiveDate, NaiveDate),
        subjects: &mut Subjects,
        data: &mut SchoolData,
    ) -> Result<(), PronoteError> {
        let call = |function: &str, body: Value| self.session.call(function, Some(tab), body);
        let entries = match section {
            Section::Courses => {
                let student = json!({ "G": self.student.kind, "L": self.student.name, "N": self.student.id });
                let page = call(
                    "PageEmploiDuTemps",
                    json!({
                        "estEDTAnnuel": false,
                        "estEDTPermanence": false,
                        "avecAbsencesEleve": false,
                        "avecRessourcesLibrePiedHoraire": false,
                        "avecAbsencesRessource": true,
                        "avecInfosPrefsGrille": true,
                        "avecConseilDeClasse": true,
                        "avecCoursSortiePeda": true,
                        "avecDisponibilites": true,
                        "avecRetenuesEleve": true,
                        "edt": { "G": 16, "L": "Emploi du temps" },
                        "ressource": student.clone(),
                        "Ressource": student,
                        "dateDebut": pronote_date(from),
                        "DateDebut": pronote_date(from),
                        "dateFin": pronote_date(to),
                        "DateFin": pronote_date(to),
                    }),
                )?;
                if page.get("ListeCours").is_none() {
                    return Err(PronoteError::Protocol("emploi du temps"));
                }
                let hours = Hours { per_day: self.blocks_per_day, endings: &self.endings };
                data.courses = courses(&page, &hours, subjects);
                data.courses_known = Some((from, to));
                return Ok(());
            }
            Section::Tasks => {
                let page = self.homework_page(today)?;
                data.homework = homework(&page, subjects).into_iter().map(|(h, _)| h).collect();
                return Ok(());
            }
            Section::Grades => {
                let (period, ..) = self.period(tab)?;
                let page = call("DernieresNotes", json!({ "Periode": period }))?;
                data.grades = grades(&page, subjects);
                data.average = mark(&page["moyGenerale"]).filter(|n| (0.0..=20.0).contains(n));
                return Ok(());
            }
            Section::Messages => {
                let page = self.threads_page()?;
                let found = crate::messages::threads(&page, subjects.service);
                if found.is_empty() && page["messagerieDesactivee"] == true {
                    return Err(PronoteError::AccessDenied);
                }
                found
            }
            Section::Menu => menus(&call("PageMenus", json!({ "date": pronote_date(today) }))?, today),
            Section::Absences => {
                let (period, start, end) = self.period(tab)?;
                let body = json!({ "periode": period, "DateDebut": pronote_date(start), "DateFin": pronote_date(end) });
                data.absences = absences(&call("PagePresence", body)?);
                return Ok(());
            }
            Section::News => news(&self.news_page()?, subjects.service).into_iter().map(|(entry, _)| entry).collect(),
            Section::Home | Section::Cards => return Ok(()),
        };
        data.entries.insert(section, entries);
        Ok(())
    }

    /// Envoie des devoirs cochés ou décochés, puis rend l'état que Pronote a vraiment gardé.
    /// Ceux qui ne sont plus dans Pronote sont ignorés.
    pub fn set_done(
        &mut self,
        service: &str,
        changes: &[(String, bool)],
        today: NaiveDate,
    ) -> Result<Vec<(String, bool)>, PronoteError> {
        // Sans l'élève, Pronote refuse tout le reste de la session
        self.student()?;
        let mut page = self.homework_page(today)?;
        let read = |page: &Value| -> Vec<(Homework, Option<String>)> {
            let items = homework(page, &mut Subjects { service, list: Vec::new() });
            items.into_iter().map(|(h, item)| (h, text(&item["N"]))).collect()
        };
        let list: Vec<Value> = read(&page)
            .into_iter()
            .filter_map(|(h, key)| {
                let (_, done) = changes.iter().find(|(id, done)| *id == h.id && *done != h.done)?;
                // E = 2 : modification
                Some(json!({ "E": 2, "TAFFait": done, "N": key? }))
            })
            .collect();
        if !list.is_empty() {
            self.session.call("SaisieTAFFaitEleve", Some(tab::HOMEWORK), json!({ "listeTAF": list }))?;
            page = self.homework_page(today)?;
        }
        Ok(read(&page).into_iter().map(|(h, _)| (h.id, h.done)).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_particulieres() {
        let m = |s: &str| mark(&json!({ "_T": 10, "V": s }));
        assert_eq!(m("15,5"), Some(15.5));
        assert_eq!(m("|1"), None, "absent");
        assert_eq!(m("|2"), None, "dispensé");
        assert_eq!(m("|6"), Some(0.0), "absent compté zéro");
        assert_eq!(m(""), None);
        assert_eq!(m("NaN"), None);
    }

    #[test]
    fn matieres_reconnues() {
        let s = |n: &str| subject("p", n);
        assert_eq!((s("MATHÉMATIQUES").name, s("MATHÉMATIQUES").emoji), ("Mathématiques".into(), "🧮".into()));
        assert_eq!(s("ANGLAIS LV1").name, "Anglais LV1");
        assert_eq!(s("ÉDUCATION PHYSIQUE ET SPORTIVE").name, "EPS");
        assert_eq!(s("PHYSIQUE-CHIMIE").name, "Physique-Chimie");
        assert_eq!(s("MATHÉMATIQUES > Écrit").name, "Mathématiques Écrit");
        assert_eq!(s("ATELIER THÉÂTRE").name, "Atelier théâtre");
        assert_eq!(s("MES PROJETS").name, "Mes projets");
        assert_eq!(subject_id("p", "Français"), subject_id("p", "FRANCAIS "));
        assert_ne!(subject_id("p", "ANGLAIS"), subject_id("q", "ANGLAIS"));
    }

    #[test]
    fn absences_et_actualites() {
        let day = |d: &str| json!({ "_T": 7, "V": d });
        let found = absences(&json!({ "listeAbsences": { "V": [
            { "G": 13, "dateDebut": day("01/12/2026 08:00:00"), "NbrHeures": "2h30", "justifie": false,
              "listeMotifs": { "V": [{ "L": "Maladie" }] } },
            { "G": 14, "date": day("03/12/2026 08:00:00"), "duree": 10, "justifie": true },
            { "G": 41, "dateDemande": day("02/12/2026"), "nature": { "V": { "L": "Retenue" } } },
            { "G": 99, "date": day("02/12/2026") },
        ] } }));
        let seen: Vec<_> = found.iter().map(|a| (a.kind, a.minutes, a.justified, a.reason.as_str())).collect();
        use AbsenceKind::*;
        assert_eq!(seen, [(Delay, 10, true, ""), (Punishment, 0, true, "Retenue"), (Absence, 150, false, "Maladie")]);

        let long = "mot ".repeat(300);
        let item = json!({ "L": "Sortie", "auteur": "Vie scolaire", "dateDebut": day("01/12/2026"), "lue": false,
            "listeQuestions": { "V": [{ "texte": { "V": format!("<p>Bonjour</p><p>{long}</p>") },
                "listePiecesJointes": { "V": [{ "L": "plan.pdf" }] } }] } });
        let page = json!({ "listeModesAff": [{ "listeActualites": { "V": [item.clone(), item] } }] });
        let found = news(&page, "p");
        assert_eq!(found.len(), 1);
        let found = &found[0].0;
        assert_eq!((found.author.as_str(), found.unread), ("Vie scolaire", 1));
        assert!(found.body.starts_with("Bonjour\nmot") && found.body.len() > 1000, "texte entier");
        assert_eq!(found.files, [File { name: "plan.pdf".into(), url: None }]);
    }

    #[test]
    fn fichiers_et_liens() {
        let found = files(&json!({ "V": [
            { "G": 1, "L": "cours.pdf", "N": "7#a" }, { "G": 0, "L": "La vidéo", "url": "https://a.fr/v" },
            { "G": 0, "L": "www.b.fr" }, { "G": 1, "L": "www.piege.pdf" }, { "G": 1 },
        ] }));
        let seen: Vec<_> = found.iter().map(|f| (f.name.as_str(), f.url.as_deref())).collect();
        assert_eq!(
            seen,
            [
                ("cours.pdf", None),
                ("La vidéo", Some("https://a.fr/v")),
                ("www.b.fr", Some("https://www.b.fr")),
                ("www.piege.pdf", None)
            ]
        );
    }

    fn read(page: Value) -> Vec<Course> {
        let endings = ["8h30", "9h00", "9h30", "10h00", "10h30", "11h00"].map(String::from);
        courses(&page, &Hours { per_day: 20, endings: &endings }, &mut Subjects { service: "p", list: Vec::new() })
    }

    fn item(start: &str, place: u64, canceled: bool, name: &str) -> Value {
        json!({ "DateDuCours": { "V": start }, "place": place, "duree": 2, "estAnnule": canceled,
            "ListeContenus": { "V": [{ "G": 16, "L": name }, { "G": 3, "L": "PROFESSEUR M." }, { "G": 17, "L": "B 204" }] } })
    }

    #[test]
    fn cours_annule_remplace_ou_incomplet() {
        let found = read(json!({ "ListeCours": [
            item("15/12/2026 09:00:00", 22, true, "MATHS"),
            item("15/12/2026 09:00:00", 22, false, "FRANCAIS"),
            item("15/12/2026 10:00:00", 24, true, "SVT"),
            { "DateDuCours": { "V": "n'importe quoi" } },
            { "DateDuCours": { "V": "15/12/2026 08:00:00" }, "place": 999, "duree": 0 },
        ] }));
        let names: Vec<_> = found.iter().map(|c| (c.start.format("%H").to_string(), c.status)).collect();
        assert_eq!(
            names,
            [
                ("08".into(), CourseStatus::Normal),
                ("09".into(), CourseStatus::Normal),
                ("10".into(), CourseStatus::Canceled)
            ]
        );
        assert_eq!(found[1].end.format("%H:%M").to_string(), "10:00");
        assert_eq!((found[1].teacher.as_str(), found[1].room.as_str()), ("Professeur M.", "B 204"));
    }

    #[test]
    fn devoirs_identiques_distingues() {
        let one = json!({ "N": "1", "Matiere": { "V": { "L": "SVT" } }, "PourLe": { "V": "16/12/2026" },
            "descriptif": { "V": "<b>Lire</b><script>x</script>" }, "TAFFait": true });
        let page = json!({ "ListeTravauxAFaire": { "V": [one, one] } });
        let found = homework(&page, &mut Subjects { service: "p", list: Vec::new() });
        assert_eq!((found[0].0.text.as_str(), found[0].0.done), ("Lire", true));
        assert_ne!(found[0].0.id, found[1].0.id);
    }
}
