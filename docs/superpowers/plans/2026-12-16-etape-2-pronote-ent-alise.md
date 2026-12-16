# Étape 2 : Pronote par l'ENT, puis Alise

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** l'utilisateur se connecte avec son ENT, voit ses vraies données Pronote, puis ajoute sa cantine Alise.

**Architecture:** `papillon-ent` devient un programme séparé qui ouvre la page web et renvoie un résultat par sa sortie standard. `papillon-pronote` parle à Pronote. `papillon-services` convertit tout vers `SchoolData`, enregistré en base puis affiché.

**Tech Stack:** Rust 1.100.1, GPUI 0.3, `wry` 0.58, `tao` 0.38, `ureq` 3, trousseau du système, SQLite.

**Spec:** `docs/superpowers/specs/2026-12-15-papillon-pc-design.md`

## Constats qui décident du plan

- Essai réel du 16 décembre 2026 : par l'ENT, Alise ouvre une session sur `webparent.paiementdp.com`. Le cookie `PHPSESSID` seul, envoyé hors de la fenêtre, donne `aliInformations.php` et `aliOperationsFin.php` en code 200, solde compris. Session refusée : code 302 vers `aliErreurSession.html`.
- Alise a changé de présentation : `fam-convive__solde`, `fam-convive__montant`, `operations__solde`, `operations__montant`, tableau `fam-tableau`. Les repères de `alise-api` 0.2.5 ne trouvent plus le solde.
- Aucune page de mot de passe n'a été repérée sur les pages vues. Elles n'ont pas toutes été visitées.
- `libellule` 0.1.4 ne se connecte que par mot de passe et ne lit ni messages, ni absences, ni actualités. Elle est sous GPL-3.0-or-later : on en reprend le chiffrement et le transport dans `papillon-pronote`, avec mention des auteurs.
- La connexion par jeton est connue par `@blockshub/pawnote-lts` 1.6.4 (GPL-3.0-or-later), utilisée par Papillon mobile.

## Global Constraints

- Aucun mot de passe ENT lu ou enregistré. Jetons et sessions dans le trousseau seulement, jamais dans SQLite, un argument de commande, un journal ou un message d'erreur.
- La session Alise n'est envoyée qu'à l'hôte `*.paiementdp.com` qui l'a créée, en `https`, sans suivre de redirection.
- Le jeton Pronote n'est accepté que depuis l'hôte Pronote choisi par l'utilisateur.
- Une seule connexion à la fois par compte. Nouveau jeton enregistré avant toute autre requête. Aucune nouvelle tentative après un refus d'identifiants. Autres échecs : 30 s, doublées, 15 min au plus ; IP suspendue : 5 min au moins.
- Données de test inventées ou anonymisées. Textes de l'app en français, tutoiement.
- Les essais avec le vrai compte sont lancés par l'utilisateur.

## Review Focus

1. L'app est fermée entre la réception d'un nouveau jeton et la fin de la synchronisation : le lancement suivant se connecte encore.
2. L'utilisateur ferme la fenêtre ENT avant la fin : retour à l'écran d'ajout, aucun compte à moitié créé.
3. Pronote en panne, Alise disponible, et l'inverse : les données en cache restent affichées avec leur date.
4. Aucun trousseau disponible : message clair, l'app marche jusqu'à la fermeture.
5. Note « Absent », « Dispensé » ou barème différent de 20 : jamais comptée comme 0 ni comparée sans conversion.

---

### Task 1 : fenêtre ENT en programme séparé

**Files:** `crates/papillon-ent/src/{lib,main,pronote,alise}.rs`, tests dans chaque module. Supprimer `examples/essai_alise.rs` à la fin.

**Interfaces:** une ligne JSON sur l'entrée standard, une seule sur la sortie.
- `Request::Pronote { url, device_uuid }`, `Request::Alise { portal }`, plus `keep_session: Option<PathBuf>` ; `Outcome::{Pronote { url, username, token }, Alise { host, session }, Cancelled, Failed { reason }}`.
- `papillon_ent::run(program: &Path, request: &Request) -> io::Result<Outcome>`, bloquant, pour l'app.
- `Debug` d'`Outcome` n'affiche ni jeton ni session.

- [ ] Tests : aller-retour JSON ; `Debug` masqué ; `https_host`, `alise_host` (déjà écrits) ; un `loginState` venu d'un autre hôte que Pronote est refusé ; sortie vide ou programme tué donne `Cancelled` ou une erreur, jamais un blocage.
- [ ] Pronote : ouvrir `InfoMobileApp.json?id=0D264427-EEFC-4810-A9E9-346942A862A4`, poser les cookies, aller sur `mobile.eleve.html?fd=1`, lire `window.loginState` (`status == 0`, `login`, `mdp`), comme `browser.tsx` de Papillon 8.6.2.
- [ ] Alise : transmettre la session seulement quand `aliInformations.php` répond 200.
- [ ] Essai hors écran (`kwin_wayland --virtual`) sans connexion : fermeture donne `Cancelled`.

### Task 2 : transport et connexion Pronote

**Files:** `crates/papillon-pronote/src/{lib,crypto,session,login,error}.rs`, `tests/connexion.rs`.

**Interfaces:**
- `login_token(&Auth, http: &dyn Http) -> Result<(Client, Auth), PronoteError>` ; `Auth { url, username, token, device_uuid, navigator_id }`.
- `PronoteError::{Credentials, SessionExpired, IpSuspended, DoubleAuth(Challenge), AccessDenied, Unavailable, Protocol}`.
- `Client::answer_challenge(...)` pour le code PIN et le nom d'appareil (`SecurisationCompteDoubleAuth`).

- [ ] Tests contre un faux serveur qui parle le même chiffrement : espace mobile (6) et cookie `appliMobile=1` ; `enConnexionAppliMobile: true`, `loginTokenSAV` ; `modeCompLog` et `modeCompMdp` passent en minuscules ; le jeton rendu est `jetonConnexionAppliMobile` ; `Acces` non nul donne la bonne erreur ; réponse tronquée donne `Protocol`, sans panique.
- [ ] Implémenter, puis connexion au serveur de démonstration d'Index Éducation, test marqué `#[ignore]`.

### Task 3 : lecture des données Pronote

**Files:** `crates/papillon-pronote/src/{timetable,homework,grades,menu,news,messages,absences}.rs`, `crates/papillon-services/src/pronote.rs`, réponses anonymisées dans `tests/donnees/`.

**Interfaces:** `PronoteSchool: SchoolService` ; `SchoolService::load` rend une erreur par rubrique, pour qu'une rubrique en panne ne bloque pas les autres.

- [ ] Tests : cours annulé, déplacé, superposé ; devoir HTML réduit en texte sans script ; note absente, dispensée ou sur 10 ; périodes ; rubriques désactivées par l'établissement masquées.
- [ ] Cocher un devoir l'envoie à Pronote (`SaisieTAFFaitEleve`) et revient en arrière si l'envoi échoue.

### Task 4 : secrets, cache et synchronisation

**Files:** `crates/papillon-store/src/{secrets,cache}.rs`, `crates/papillon-services/src/sync.rs`.

**Interfaces:** `Secrets` (trousseau, et une version en mémoire pour les tests) ; `Store::{save_data, load_data}(service_id) -> (SchoolData, DateTime)` ; `Sync::refresh(account, now) -> SyncReport`.

- [ ] Tests : deux demandes simultanées font une seule connexion ; le jeton est enregistré avant la première lecture ; refus d'identifiants puis cinq appels donnent une seule requête ; attentes 30 s, 60 s, plafond 15 min, 5 min pour une IP suspendue ; retirer un service efface son cache et ses secrets, pas ceux des autres ; aucun secret dans le fichier SQLite.
- [ ] L'app affiche le cache d'abord, synchronise en arrière-plan, puis montre « Mis à jour à 10:21 » ou l'erreur avec quoi faire.

### Task 5 : ajouter un compte

**Files:** `crates/papillon-ui/src/text_field.rs`, `crates/papillon-app/src/screens/{welcome,add_account,phone}.rs`, `state.rs`, `shell.rs`.

- [ ] Champ de texte : saisie, accents et touches mortes, sélection, copier, coller, masquage ; tests au clavier simulé.
- [ ] Premier lancement : « Pronote par l'ENT » ou « Voir avec un compte d'exemple ». Coller l'adresse de son Pronote, ou celle de la page où l'on est arrivé, suffit.
- [ ] Écran de double authentification, reconnexion, retrait d'un service ou d'un compte avec confirmation.
- [ ] Profiter du champ pour renommer une matière et ajouter une tâche perso, reportés de l'étape 1.

### Task 6 : Alise

**Files:** `crates/papillon-services/src/alise.rs`, `screens/{cards,phone}.rs`.

**Interfaces:** `Alise: SchoolService` (solde, opérations, réservations, menu, QR code) ; `balance` quitte `papillon-ent` pour ce module.

- [ ] Relever la structure masquée de chaque page avec l'essai, lancé par l'utilisateur, avant d'écrire sa lecture. Une page non relevée est masquée, pas devinée.
- [ ] Tests sur pages inventées de même structure : solde négatif, montants à espaces, 302 donne « reconnexion nécessaire », page inconnue donne une erreur et jamais un solde de 0.
- [ ] Connexion par l'ENT ou par identifiants. Confirmer le nom lu avant de lier la carte au compte.
- [ ] Réserver ou annuler un repas demande une confirmation, et n'est jamais relancé tout seul.
- [ ] « Utiliser sur mon téléphone » : identifiant, mot de passe masqué et numéro de site si la connexion s'est faite par identifiants. Par l'ENT : explique qu'Alise n'a donné aucun mot de passe, et qu'il faut demander ses identifiants à l'intendance.

### Task 7 : essais réels et vérification

- [ ] L'utilisateur se connecte à Pronote, relance l'app deux fois, puis ajoute Alise. Comparer avec lui un jour de cours, une moyenne et le solde.
- [ ] `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --check`.
- [ ] Chercher jetons, sessions et noms dans la base, les journaux et les données de test : rien.
- [ ] README et crédits à `libellule` et `pawnote-lts`.

## État au 16 décembre 2026

Fait et testé : tâches 1 à 5, et le solde de la tâche 6. Essais automatiques avec un faux serveur, et sur le serveur de démonstration public (connexion, lecture, jeton obtenu par la fenêtre).

Changements par rapport au plan :
- La fenêtre ENT est l'appli relancée avec `--fenetre-ent`, et non un second programme à installer.
- Le serveur de démonstration n'enregistre pas les jetons qu'il donne : se reconnecter avec un jeton n'est vérifié que sur le faux serveur.
- Les devoirs cochés sont gardés ici puis envoyés à la mise à jour suivante, au lieu d'être annulés en cas d'échec.

Reste : essais avec le vrai compte (tâche 7) ; opérations, réservations, menu et QR code d'Alise, dont il faut d'abord relever la structure ; connexion à Alise par identifiants ; comptes parent.
