<p align="center"><img src="packaging/icone.svg" width="128" alt=""></p>

<h1 align="center">Papillon PC</h1>

<p align="center">Ton emploi du temps, tes devoirs, tes notes et tes messages Pronote, sur ordinateur.<br>Écrit en Rust, par Foxy.</p>

![L'accueil : la journée en paysage animé, les devoirs et la moyenne](docs/images/accueil.webp)

Papillon PC reprend les idées et l'apparence de [Papillon](https://github.com/PapillonApp/Papillon), l'application scolaire libre pour téléphone, et les adapte au grand écran avec [GPUI](https://crates.io/crates/gpui).

> [!NOTE]
> **Projet personnel et non officiel**, fait pour moi et quelques amis. Il n'est ni fait, ni validé, ni soutenu par l'équipe de Papillon, à qui appartiennent le nom et le logo Papillon. Pour l'application officielle, sur téléphone, c'est [par ici](https://github.com/PapillonApp/Papillon). Un problème avec Papillon PC ? Il se signale sur ce dépôt, pas chez eux.

## Ce que fait l'application

- **Accueil** : la journée défile dans un paysage qui suit l'heure, avec les temps libres entre les cours.
- **Cours** : la semaine entière, les salles, les cours annulés ou modifiés.
- **Tâches** : une semaine à la fois, rangée par jour. Un devoir posté plusieurs fois n'apparaît qu'une fois, et le cocher met Pronote à jour.
- **Notes, absences, actualités, messages** : lire, répondre, écrire, ouvrir les pièces jointes et les liens.
- **Cantine** : le solde Alise par l'ENT, et le menu trouvé sur le site de l'établissement. Si c'est une image, Papillon peut la lire et afficher les plats, avec une clé [Groq](https://console.groq.com/keys) gratuite à mettre dans les réglages.
- **Mises à jour** : un bouton apparaît dès qu'une version sort, et une option l'installe à l'ouverture.
- **Plusieurs comptes**, chacun avec sa cantine, son fond, ses matières et ses rubriques.

| | |
| --- | --- |
| ![Les tâches de la semaine](docs/images/taches.webp) | ![L'emploi du temps](docs/images/cours.webp) |
| ![Les notes, thème sombre](docs/images/notes-sombre.webp) | ![L'accueil, thème sombre](docs/images/accueil-sombre.webp) |

Les personnes et les notes de ces images sont inventées.

## Où ça en est

| | État |
| --- | --- |
| Pronote par l'ENT, compte élève | utilisé avec un vrai compte (Auvergne-Rhône-Alpes) |
| Solde Alise par l'ENT | utilisé avec un vrai compte |
| Envoi de messages, pièces jointes | écrits, encore peu essayés |
| Linux | essayé |
| Windows, macOS | installateurs préparés, pas encore essayés |
| Enseignement supérieur et sa cantine | prévu pour la rentrée 2028 |
| ÉcoleDirecte, Skolengo | pas prévus pour l'instant |

### À ne pas oublier

- [ ] **Avant la rentrée 2028** : connecter l'établissement du supérieur (emploi du temps, notes) et son service de restauration. C'est l'étape 4 du [plan](docs/superpowers/specs/2026-12-15-papillon-pc-design.md).

## Installer

Tout se télécharge dans les [releases](https://github.com/Julien0ff/papillon-pc/releases).

**Windows** : lance `Papillon-PC-…-Windows.exe`. Aucun droit d'administrateur n'est demandé. Le programme n'est pas signé : Windows peut afficher un avertissement.

**Linux** :

| Distribution | Commande |
| --- | --- |
| Debian 12+, Ubuntu 22.04+, Mint | `sudo apt install ./papillon-pc_*_amd64.deb` |
| Fedora | `sudo dnf install ./papillon-pc-*.x86_64.rpm` |
| openSUSE | `sudo zypper --no-gpg-checks install ./papillon-pc-*.x86_64.rpm` |
| Arch, Manjaro, CachyOS | `sudo pacman -U papillon-pc-*-x86_64.pkg.tar.zst` |
| Les autres | `tar xf papillon-pc-*-linux-x86_64.tar.gz`, puis `./papillon-pc-*-linux-x86_64/installer.sh` |

Avec l'archive, il faut aussi `webkit2gtk-4.1`. `installer.sh --supprimer` retire l'application.

**macOS** (puce Apple) : ouvre le `.dmg` et glisse l'application dans Applications. Elle n'est pas signée par Apple : au premier lancement, autorise-la dans Réglages Système, Confidentialité et sécurité.

### Mises à jour

L'application s'installe elle-même sous Windows et avec l'archive Linux, après avoir vérifié l'empreinte du fichier. Avec un paquet `.deb`, `.rpm` ou Arch, et sur Mac, elle ouvre la page de téléchargement.

### Depuis les sources

Avec [rustup](https://rustup.rs), la bonne version de Rust s'installe toute seule.

```sh
cargo run --release -p papillon-app
```

## Tes données

- Tu tapes ton mot de passe sur le site de ton ENT, dans une fenêtre à part. Papillon PC ne le lit pas et ne l'enregistre pas.
- Le jeton donné par Pronote et la session d'Alise vont dans le trousseau de ton système, jamais dans un fichier.
- Tes cours, notes et messages sont gardés sur ton ordinateur, dans un dossier réservé à ton utilisateur.
- Les pièces jointes ouvertes sont enregistrées dans `Téléchargements/Papillon PC`.
- L'application parle à ton ENT, à ton Pronote et à Alise, et au site de ton établissement si tu y as relié le menu. Si tu actives la lecture du menu, l'image du menu (et elle seule) est envoyée à Groq avec ta clé, gardée dans le trousseau du système. À l'ouverture, elle demande aussi à GitHub s'il existe une nouvelle version.

## Raccourcis

| Touche | Effet |
| --- | --- |
| `Tab`, `Maj+Tab` | passer d'un élément à l'autre |
| `Entrée`, `Espace` | activer |
| flèches | déplacer un curseur |
| `Échap` | fermer un détail |
| `Ctrl+,` (`Cmd+,` sur Mac) | réglages |
| `Ctrl+Entrée` (`Cmd+Entrée` sur Mac) | envoyer un message |
| `Ctrl+Q` (`Cmd+Q` sur Mac) | quitter |

## Organisation

- `crates/papillon-core` : données, calculs de moyennes, couleurs, réglages
- `crates/papillon-services` : comptes d'exemple et mise à jour des services
- `crates/papillon-pronote` : connexion à Pronote et lecture des données
- `crates/papillon-alise` : lecture d'Alise
- `crates/papillon-ent` : fenêtre de connexion à l'ENT
- `crates/papillon-store` : enregistrement sur l'ordinateur (SQLite) et trousseau du système
- `crates/papillon-ui` : thème, composants, animations
- `crates/papillon-app` : fenêtre et écrans
- `packaging` : icône et installateurs

```sh
cargo test --workspace
cargo test -p papillon-pronote -- --ignored                                   # serveur de démonstration de Pronote
cargo run -p papillon-app --example captures --features captures -- dossier   # images de chaque écran
PAPILLON_FPS=1 cargo run --release -p papillon-app                           # joue la journée et mesure la fluidité
```

Les installateurs se fabriquent avec `packaging/linux/paquet.sh`, `packaging/macos/paquet.sh` et `packaging/windows/installateur.iss`, ou tous ensemble par l'action GitHub « Installateurs ».

Pour publier une version : changer `version` dans `Cargo.toml`, puis envoyer l'étiquette du même numéro, par exemple `git tag v0.3.0 && git push origin v0.3.0`. GitHub fabrique les installateurs, essaie les paquets Linux et publie la release.

## Licence et crédits

Distribué sous licence [GPL-3.0](LICENSE), comme Papillon, dont viennent l'identité visuelle et le logo affiché dans l'application. L'icône de Papillon PC est originale. Les polices sont sous [licence OFL](crates/papillon-ui/assets/fonts/OFL.txt). Les icônes sont les [Papicons](crates/papillon-ui/assets/icons/LICENSE), sous licence MIT.

La connexion à Pronote reprend le travail de [libellule](https://crates.io/crates/libellule) (chiffrement) et de [pawnote-lts](https://www.npmjs.com/package/pawnote-lts) (échanges), tous deux sous licence GPL-3.0-or-later.
