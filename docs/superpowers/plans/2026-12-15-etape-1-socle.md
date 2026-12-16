# Étape 1, socle et maquette vivante : plan de réalisation

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** une appli de bureau Rust qui s'ouvre sur la maquette D, avec Accueil animé, Cours, Tâches, Notes, rubriques simples, changement de compte et personnalisation, sur des données de démonstration.

**Architecture:** `papillon-core` contient les modèles et calculs purs. `papillon-services` fournit le service de démonstration derrière l'interface `SchoolService`. `papillon-store` garde réglages et tâches cochées dans SQLite. `papillon-ui` porte le design system GPUI, et `papillon-app` assemble les écrans autour d'un état unique.

**Tech Stack:** Rust 1.100.1, GPUI 0.3 et `gpui_platform` 0.3, chrono, serde, rusqlite (SQLite intégré).

**Spec:** `docs/superpowers/specs/2026-12-15-papillon-pc-design.md`

## Global Constraints

- `rust-toolchain.toml` fixe `1.100.1` ; licence `GPL-3.0-only` dans chaque paquet.
- `gpui_platform` avec les features `wayland` et `x11`, sinon aucune fenêtre ne s'ouvre sous Linux.
- Couleurs : vert `#29947A` ; clair `#FFFFFF` et `#F3F6F7` ; sombre `#000000` et cartes `#121212`.
- Police SN Pro ; tailles 34, 28, 24, 21, 19, 17, 15, 14, 13 px ; titre d'accueil 56 px.
- Arrondis : cours et widgets 25, tâches et listes 20, accès rapides 22, boutons en pilule de 50 px de haut.
- Ressort : raideur 300, amortissement 20, masse 1. Listes : 300 ms, sortie exponentielle.
- « Animations réduites » coupe tout mouvement non déclenché par l'utilisateur.
- Textes en français, tutoiement. Aucune requête réseau dans cette étape.
- Fenêtre minimale 900 × 600.
- Pas de commit : le dossier n'est pas un dépôt Git et l'utilisateur ne l'a pas demandé.

## Hors de cette étape

Collections d'images en ligne (étape 2, avec le client réseau) ; couleurs du système, recherche, traductions et trajet (étape 5) ; trousseau, synchronisation et ENT (étape 2).

## Review Focus

1. Week-end ou soirée : l'Accueil dit « Aucun cours aujourd'hui » ou « Journée terminée », sans paysage vide ni position hors cadre. (Tâche 1)
2. Aucune note, ou seulement des notes non comptées : « Pas encore de moyenne », jamais -1 ni NaN. (Tâche 1)
3. Base de réglages illisible ou valeur inconnue : l'appli démarre avec les réglages par défaut et garde l'ancien fichier. (Tâche 3)
4. Changement de compte pendant l'animation de la journée : lecture arrêtée, aucune donnée de l'autre compte affichée. (Tâche 5)
5. Image de fond supprimée du disque : retour au paysage animé. (Tâche 7)

---

### Task 1: Modèles et calculs

**Files:**
- Create: `Cargo.toml`, `rust-toolchain.toml`, `LICENSE`, `crates/papillon-core/{Cargo.toml,src/lib.rs}`
- Create: `crates/papillon-core/src/{model,grades,day,color}.rs` (tests dans chaque module)

**Interfaces produites:**
- `model` : `Subject { id, name, emoji, color: Rgb }`, `Course { id, subject_id, start: NaiveDateTime, end: NaiveDateTime, room, teacher, status: CourseStatus }` avec `CourseStatus::{Normal, Canceled, Edited}`, `Homework { id, subject_id, text, due: NaiveDate, done, custom }`, `Grade { subject_id, title, date, value: Option<f64>, out_of, coefficient, class_average: Option<f64>, bonus, optional }`, `Entry { title, body, trailing }`, `SchoolData { subjects, courses, homework, grades, entries: BTreeMap<Section, Vec<Entry>> }`, `Section::{Home, Courses, Tasks, Grades, Messages, Cards, Menu, Absences, News}`
- `grades` : `subject_average(&[Grade]) -> Option<f64>`, `general_average(&[Grade]) -> Option<f64>`, `history(&[Grade]) -> Vec<(NaiveDate, f64)>`
- `day` : `DAY_START: f32 = 8.0`, `DAY_END: f32 = 17.0`, `day_state(&[&Course], hour: f32) -> DayState` avec `DayState::{Empty, Before { next }, During { course, left_min }, Break { next, in_min, label }, Finished}` ; `clock(f32) -> String` ; `duration(u32) -> String`
- `color` : `Rgb(u32)`, `Rgb::adjust(self, f32) -> Rgb`, `Rgb::mix(self, Rgb, f32) -> Rgb`, `sky(hour: f32) -> (Rgb, Rgb)`

- [x] **Step 1: Tests qui échouent.** Assertions :
  - `Rgb(0x29947A).adjust(0.5) == Rgb(0x94CABD)` et `adjust(-1.0) == Rgb(0)` (arrondi JavaScript `Math.round`).
  - `sky(8.0) == (Rgb(0x9DB7E6), Rgb(0xFFC9A3))`, `sky(17.0) == (Rgb(0xA79BDD), Rgb(0xFFB493))`, heures hors plage bornées.
  - Moyenne : 10/20 coef 1 et 16/20 coef 3 donnent 14,5 ; 5/10 donne 10 ; une note facultative de 4 avec un 15 donne 15 ; un bonus 12/20 ajouté à 10/20 donne 12/21×20 ; liste vide ou coefficient 0 donne `None`.
  - Moyenne générale : moyenne des matières à poids égal.
  - Journée : 10 h 30 pendant un cours de 10 h à 11 h donne `During` avec 30 min ; cours annulé ignoré ; liste vide donne `Empty` ; 18 h donne `Finished` ; 7 h donne `Before` ; pause avant 11 h « Pause matinale », avant 14 h « Pause méridienne », sinon « Pause de l'après-midi ».
  - `clock(10.5) == "10:30"`, `clock(9.9999) == "10:00"`, `duration(75) == "1 h 15"`, `duration(60) == "1 h"`.
- [x] **Step 2:** `cargo test -p papillon-core` échoue.
- [x] **Step 3:** porter `utils/adjustColor.ts` et `utils/grades/algorithms/subject.ts` de Papillon 8.6.2, puis écrire `day`.
- [x] **Step 4:** `cargo test -p papillon-core` passe.

### Task 2: Comptes, réglages et service de démonstration

**Files:**
- Create: `crates/papillon-core/src/{account,settings}.rs`
- Create: `crates/papillon-services/{Cargo.toml,src/lib.rs,src/demo.rs}`

**Interfaces produites:**
- `Account { id, first_name, last_name, class_name, school, services: Vec<ServiceLink> }`, `ServiceLink { id, kind: ServiceKind }`, `ServiceKind::{Demo, DemoCanteen, Pronote, EcoleDirecte, Skolengo, Turboself, Ard, Alise, Izly, Multi, Appscho}` avec `is_canteen()` et `label()`
- `Settings { accent: Accent, theme: ThemeMode, font: FontChoice, reduce_motion: bool, grade_scale: GradeScale, active_account: String, accounts: BTreeMap<String, AccountSettings> }`
- `AccountSettings { wallpaper: Wallpaper, hidden: BTreeSet<Section>, subjects: BTreeMap<String, SubjectStyle>, hide_name: bool, done: BTreeMap<String, bool> }` ; `Wallpaper::{Landscape, Gradient { colors: Vec<Rgb>, seed: u32 }, Image { path }}`
- `Accent` : Rose `#DD007D`, Jaune `#E8B048`, Vert `#29947A`, Violet `#C400DD`, Bleu `#48B7E8`, Noir `#6D6D6D`
- `trait SchoolService { fn kind(&self) -> ServiceKind; fn sections(&self) -> &[Section]; fn load(&self, today: NaiveDate) -> Result<SchoolData, ServiceError>; }`
- `demo::accounts() -> Vec<Account>` : Camille (Première 3, avec cantine) et Noé (4e B, sans cantine) ; `load_account(&Account, today) -> Result<(SchoolData, Vec<Section>), ServiceError>`

- [x] **Step 1: Tests.** Camille a `Cards` et `Menu`, Noé non ; les identifiants de cours, tâches et notes des deux comptes sont disjoints ; les cours tombent dans la semaine de `today`, celle qui suit si `today` est un samedi ou un dimanche ; un `Settings` en JSON fait l'aller-retour ; un JSON `{}` donne `Settings::default()`.
- [x] **Step 2:** échec, puis **Step 3:** implémentation avec les données de la maquette D, puis **Step 4:** `cargo test -p papillon-core -p papillon-services` passe.

### Task 3: Stockage local

**Files:** Create `crates/papillon-store/{Cargo.toml,src/lib.rs}`

**Interfaces produites:** `Store::open(&Path) -> Result<Store, StoreError>`, `Store::open_or_recover(&Path) -> (Store, bool)`, `load_settings(&self) -> Settings`, `save_settings(&self, &Settings) -> Result<(), StoreError>`. Table `documents(key TEXT PRIMARY KEY, json TEXT NOT NULL)`.

- [x] **Step 1: Tests** dans un dossier temporaire : sauvegarde puis relecture après réouverture ; JSON invalide en base donne les réglages par défaut ; fichier qui n'est pas une base renommé en `.illisible`, puis nouvelle base utilisable et drapeau à `true`.
- [x] **Step 2:** échec, **Step 3:** implémentation, **Step 4:** `cargo test -p papillon-store` passe.

### Task 4: Design system GPUI

**Files:** Create `crates/papillon-ui/{Cargo.toml,src/lib.rs,src/theme.rs,src/assets.rs,src/motion.rs,src/components.rs,src/slider.rs,src/landscape.rs,src/mesh.rs}`, `crates/papillon-ui/assets/{fonts,icons}`

**Interfaces produites:**
- `Theme { dark, accent, bg, over, text, secondary, item, line, soft, font }`, `Theme::new(&Settings, system_dark: bool) -> Theme`, `course_colors(Rgb, dark, canceled) -> CourseColors { top, bottom, border, ink }`
- `Assets: AssetSource`, `load_fonts(&App) -> anyhow::Result<()>`, `icon(name, size, color) -> Svg`
- `motion::SPRING: SpringConfig`, `enter(element, id, index, reduce) -> AnyElement`
- `components::{pill, card, title, pressable}` ; `slider(id, value: f32, range, accent, on_change) -> impl IntoElement`, utilisable à la souris et aux flèches
- `landscape(hour, dark) -> impl IntoElement` ; `mesh::render(colors: &[Rgb], seed, w, h) -> Arc<RenderImage>`

- [x] **Step 1: Tests** : toutes les icônes utilisées et toutes les polices existent ; `course_colors(Rgb(0x3568D4), false, false)` vaut `adjust(.85)`, `adjust(.6)`, `adjust(-.5)` ; même graine, mêmes pixels, autre graine, autres pixels ; une liste de couleurs vide ne panique pas ; texte sur la couleur principale à contraste d'au moins 4,5 pour les six couleurs.
- [x] **Step 2 à 4:** échec, implémentation, `cargo test -p papillon-ui` passe. Reprendre le tirage `mulberry32` de `utils/generative.ts`.

### Task 5: Fenêtre, navigation et Accueil

**Files:** Create `crates/papillon-app/{Cargo.toml,src/main.rs,src/state.rs,src/shell.rs,src/screens/{mod,home}.rs}`

**Interfaces produites:** `AppState` (sans dépendance à GPUI) : `new(Settings, NaiveDateTime)`, `switch_account(&str)`, `go(Section)`, `visible_sections() -> Vec<Section>`, `set_hour(f32)`, `toggle_play()`, `tick(dt: f32)`, `select_day(NaiveDate)`, `toggle_homework(&str)`, `remaining() -> usize`. `Shell: Render` possède `AppState`, `Store` et le détail ouvert.

- [x] **Step 1: Tests de `AppState`** : changer de compte arrête la lecture, revient à l'Accueil et ne garde aucun identifiant de l'ancien compte ; une tâche cochée chez Camille survit à un aller-retour et n'apparaît pas chez Noé ; `tick` s'arrête à 17 h ; « Voir ma journée » repart de 8 h en fin de journée ; une rubrique masquée disparaît, et l'Accueil ne peut pas être masqué.
- [x] **Step 2 à 4:** échec, implémentation, tests passent.
- [x] **Step 5:** écran Accueil conforme à la maquette D : paysage, jours, cours à hauteur animée (172 en cours, 96 passés, 122 à venir), papillon, curseur d'heure, accès rapides, tâches et moyenne.
- [x] **Step 6:** la fenêtre s'ouvre, capture d'écran vérifiée en clair et en sombre.

### Task 6: Cours, Tâches, Notes et rubriques simples

**Files:** Create `crates/papillon-app/src/screens/{courses,tasks,grades,simple}.rs`

- [x] **Step 1: Tests** : `simulate(&[Grade], subject_id, value) -> Option<f64>` recalcule la moyenne générale avec une note ajoutée de coefficient 1 ; deux cours simultanés reçoivent deux colonnes via `columns(&[&Course]) -> Vec<(usize, usize)>`.
- [x] **Step 2 à 4:** échec, implémentation, tests passent.
- [x] **Step 5:** Cours en semaine avec semaines précédente et suivante et détail au clic, fermé par Échap ; Tâches avec progression et coche ; Notes avec moyenne, simulation et barres ; listes simples pour les autres rubriques. Captures vérifiées.

### Task 7: Comptes et personnalisation

**Files:** Create `crates/papillon-app/src/screens/settings.rs`

- [x] **Step 1: Tests** : changer le fond de Camille ne change pas celui de Noé ; un fond image dont le fichier manque donne `Wallpaper::Landscape` par `effective_wallpaper(&Wallpaper) -> Wallpaper`.
- [x] **Step 2 à 4:** échec, implémentation, tests passent.
- [x] **Step 5:** menu de comptes dans la barre latérale ; page Réglages avec fond (paysage, dégradé avec couleurs et tirage au hasard, image choisie), couleur, thème, police, matières (couleur et emoji), rubriques, nom masqué, barème, animations réduites. Chaque changement est enregistré aussitôt et retrouvé au redémarrage.

### Task 8: Vérification finale

**Files:** Create `README.md`

- [x] `cargo test --workspace` et `cargo clippy --workspace --all-targets -- -D warnings` passent.
- [x] Fluidité mesurée avec `PAPILLON_FPS=1` pendant « Voir ma journée », en version optimisée : proche de 90 images/s sur le PC de l'utilisateur. Résultat : 79 à 85 images/s, médiane 11,2 ms, 99 % sous 23 ms. Quelques images sont encore sautées, à reprendre à l'étape 5.
- [x] README : présentation, lancement, licence, crédits à Papillon, mention « non officiel ».
