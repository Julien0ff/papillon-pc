# Papillon PC : document de conception

Date : 15 décembre 2026
Statut : validé par l'utilisateur le 15 décembre 2026
Maquette de référence : version D, https://claude.ai/artifact/1eWPDCrbyY1YExGMqPNUEz#play-PapillonPC

## Intention

Faire une vraie version PC de [Papillon](https://github.com/PapillonApp/Papillon), l'appli scolaire libre, avec son identité visuelle et des animations très soignées. Elle doit donner l'impression d'avoir été pensée pour un ordinateur, pas d'être une appli de téléphone agrandie.

## Objectifs

- Écrire le code de l'application en Rust partout où c'est possible.
- Fonctionner sous Linux, Windows et macOS.
- Couvrir tous les services et toutes les rubriques de Papillon dès la première version publiée.
- Se connecter à Pronote en passant par un ENT. C'est le cas de l'utilisateur, donc le premier service construit.
- Respecter la direction artistique et le design system de Papillon.

## Hors périmètre

- Versions téléphone, widgets iOS et Android, intégration Siri.
- Les fonctions « magiques » de classement automatique des devoirs.
- Toute mesure d'audience : Papillon utilise PostHog, la version PC n'envoie aucune statistique.

## Ce qui serait un échec

- Des animations saccadées sur un PC portable courant.
- Un compte bloqué ou une IP suspendue par Pronote à cause de connexions répétées.
- Des identifiants enregistrés en clair.
- Une moyenne ou un horaire faux présenté comme certain.

## Contraintes

- **Licence :** Papillon est en GPL-3.0. Papillon PC le sera aussi, avec son code source publié.
- **Nom et logo :** la licence couvre le code, pas forcément le droit d'utiliser la marque. Il faut l'accord de l'équipe de Papillon avant toute publication sous ce nom.
- **Ce qui ne sera pas en Rust :** les requêtes SQL, et un court script JavaScript injecté dans la page de l'ENT pour récupérer le jeton de connexion.
- **Version de Rust :** GPUI 0.3 ne compile pas avec Rust 1.96.1. Le projet fixe la version 1.100.1 dans `rust-toolchain.toml` ; `rustup` l'installe à côté de la version existante.

## Approches étudiées

| Approche | Pour | Contre |
|---|---|---|
| **GPUI 0.3 (retenue)** | Tout en Rust, dessiné par la carte graphique ; 90 images/s mesurées sur la scène la plus exigeante ; ressorts identiques à ceux de Papillon | Styles des maquettes à traduire en Rust ; fenêtre web séparée nécessaire pour l'ENT ; bibliothèque jeune, qui évolue vite |
| Dioxus | CSS, donc maquettes reprises presque telles quelles | 20 à 42 images/s sur l'effet principal de l'accueil sous Linux |
| Electron et React | Réutilise directement le code TypeScript des services | Pas en Rust, plus lourd |

Dioxus avait d'abord été retenu. L'utilisateur a accepté de passer à GPUI si la mesure le montrait nettement plus fluide, ce qui est le cas.

## Vérifications déjà faites

- **Pronote en Rust :** la bibliothèque `libellule` 0.1.4 s'est connectée au serveur de démonstration public d'Index Éducation et a lu les périodes et les notes.
- **Limite de `libellule` :** elle ne propose que la connexion par identifiant et mot de passe, et ne gère ni le jeton mobile, ni les messages, ni les actualités, ni les absences.
- **Fluidité :** scène de l'accueil pilotée en continu par Rust, sur le PC de l'utilisateur (Iris Xe, 2880 × 1800 à 90 Hz, KDE Wayland), trois essais alternés.

| | Images/s | Image médiane | 99 % des images sous |
|---|---|---|---|
| GPUI 0.3 | 90 | 11,1 ms | 12,2 ms |
| Dioxus 0.7 | 23 à 38 | 25 à 43 ms | 73 ms |

Limites de la mesure : prototypes en compilation de développement, scènes équivalentes mais pas identiques, et Dioxus dessinait à l'échelle 2 contre 1,6 pour GPUI, donc environ 1,6 fois plus de pixels. Windows et macOS n'ont pas été mesurés.

## Expérience

### Navigation

Barre latérale fixe : Accueil, Cours, Tâches, Notes, puis Messages, Cartes, Menu, Absences, Actualités. En bas : compte actif, changement de compte, réglages. Une rubrique que le service connecté ne propose pas est masquée.

### Accueil

1. Le paysage de la journée. Le titre annonce le cours en cours, ou la pause, avec la salle, le prof et le temps restant. Le papillon est placé à l'heure réelle. On peut glisser l'heure, lancer « Voir ma journée » et changer de jour.
2. Quatre accès rapides : Cartes, Menu, Absences, Actualités, chacun avec son information clé.
3. Les prochaines tâches et la moyenne avec sa courbe.

### Rubriques

- **Cours :** semaine complète, semaine précédente et suivante, cours annulés ou modifiés visibles, détail au clic, calendriers iCal.
- **Tâches :** par échéance, cochables, pièces jointes, tâches personnelles.
- **Notes :** par période et par matière, moyennes de l'élève et de la classe, simulation d'une note.
- **Messages :** lecture, réponse, nouveau message quand le service le permet.
- **Cartes et Menu :** solde, historique, réservation, QR code, menu de la semaine.
- **Absences et Actualités :** liste, détail, marquage comme lu.
- **Réglages :** comptes et services, personnalisation, rubriques affichées, barème des notes, trajet, langue, animations réduites, à propos.

### Comptes et services liés

- Plusieurs comptes (soi, frère ou sœur, enfants). Chacun a son nom, sa photo, son établissement et **ses propres services** : un ou plusieurs services scolaires, et sa cantine s'il en a une.
- Un service de cantine s'ajoute depuis un compte existant ou seul. L'ajout propose d'abord les cantines accessibles avec la connexion déjà faite, puis la connexion par identifiants.
- Changer de compte change d'un coup les données, le fond, les rubriques affichées et les cartes de cantine. Les données de deux comptes ne se mélangent jamais.
- Retirer un service efface ses données locales et ses jetons, sans toucher au reste du compte. Retirer un compte retire tous ses services. Les deux demandent une confirmation.

### Personnalisation

| Réglage | Portée | Choix, repris de Papillon |
|---|---|---|
| Fond de l'accueil | Par compte | Paysage animé (par défaut, propre à la version PC), dégradé généré à partir de couleurs choisies ou au hasard, image des collections de Papillon et de Radiance, image personnelle |
| Couleur principale | Toute l'appli | Rose, jaune, vert, violet, bleu, noir |
| Couleurs du système | Toute l'appli | Équivalent de Material You, là où le système donne sa couleur d'accent |
| Thème | Toute l'appli | Clair, sombre, automatique |
| Police | Toute l'appli | SN Pro, Fixel Text, Oxanium, Courgette, IBM Plex Serif |
| Matières | Par compte | Nom, couleur, emoji |
| Rubriques affichées | Par compte | Chaque rubrique peut être masquée |
| Profil | Par compte | Nom, photo, masquage du nom sur l'accueil |

Le papillon, les cours et le déplacement de l'heure restent présents quel que soit le fond ; un voile garde le texte lisible sur une image. Les collections d'images se chargent depuis Internet seulement quand on ouvre leur page, et l'image choisie est gardée sur l'ordinateur.

### Confort PC

- Recherche globale avec `Ctrl+K` (`Cmd+K` sur macOS), navigation complète au clavier.
- Notifications système pour une nouvelle note, un cours annulé ou un message, désactivables.
- Consultation hors ligne des dernières données, avec leur date de mise à jour affichée.
- Fenêtre redimensionnable à partir de 900 × 600.

## Design system

Source : https://docs.papillon.bzh/design pour les principes et les composants, et le code de la v8.6.2 pour les valeurs.

- **Couleurs :** vert `#29947A` ; clair : fond `#FFFFFF`, arrière-plan `#F3F6F7` ; sombre : fond `#000000`, cartes `#121212`. Palette de 20 couleurs pour les matières, déclinées avec la fonction `adjust` de Papillon.
- **Typographie :** SN Pro. Titres 34, 28, 24, 21 et 19 px ; titre d'élément 17 px ; texte 15 et 14 px ; légende 13 px.
- **Arrondis :** cours et widgets 25 px, tâches et listes 20 px, accès rapides 22 px, boutons en pilule de 50 px de haut.
- **Icônes :** Papicons.
- **Mouvement :** ressort de masse 1, amortissement 20, raideur 300. Listes : 300 ms, sortie exponentielle. Le réglage « animations réduites » du système est respecté.
- **Principes :** informer en un minimum d'actions, s'adapter à la plateforme, rester honnête.

Écarts assumés : titre d'accueil plus grand, certains textes foncés pour la lisibilité, cours teintés comme dans le code actuel plutôt qu'en couleur pleine comme sur certaines captures de la doc.

## Architecture

Un espace de travail Cargo découpé en paquets :

| Paquet | Rôle |
|---|---|
| `papillon-core` | Modèles communs, interface d'un service scolaire et de ses capacités, calcul des moyennes, coordination des connexions |
| `papillon-store` | Base SQLite locale et accès au trousseau du système |
| `papillon-services` | Un module par service, plus un service de démonstration |
| `papillon-ui` | Jetons de design et composants GPUI |
| `papillon-ent` | Petit programme séparé qui ouvre la fenêtre web de l'ENT avec `wry` |
| `papillon-app` | Fenêtre, navigation, écrans, notifications |

L'interface ne parle jamais directement à un service. Elle lit la base locale, affichée immédiatement, pendant qu'une synchronisation en arrière-plan la met à jour. Un service en panne n'empêche donc pas de voir les autres.

## Connexion Pronote par l'ENT

Même principe que l'appli mobile :

1. L'utilisateur cherche son établissement ou colle l'adresse de son Pronote.
2. Une fenêtre web s'ouvre sur la page mobile de Pronote, qui redirige vers l'ENT. L'utilisateur s'y connecte normalement. Papillon PC ne lit pas et n'enregistre pas son mot de passe ENT.
3. Un script injecté récupère l'identifiant et le jeton mobile que Pronote délivre à la fin. Il n'envoie ce résultat que depuis le domaine Pronote attendu.
4. Le code Rust échange ce jeton contre une session. Si Pronote demande un code PIN ou un nom d'appareil, l'appli l'affiche.

La fenêtre web tourne dans un programme séparé, lancé par l'appli, car GPUI et le moteur web ont chacun leur boucle d'affichage. Il renvoie le jeton par un canal privé entre les deux programmes, jamais en argument de commande ni dans un fichier. Ce montage reste à vérifier au début de l'étape 2.

Règles reprises de Papillon, car un jeton ne sert qu'une fois :

- Une seule connexion à la fois par compte ; les demandes simultanées attendent son résultat.
- Le nouveau jeton est enregistré dès sa réception, avant toute autre requête.
- Après un refus d'identifiants, aucune nouvelle tentative automatique : l'utilisateur doit se reconnecter.
- Après une autre erreur, attente de 30 secondes, doublée à chaque échec, jusqu'à 15 minutes. Après une suspension d'IP, 5 minutes au minimum.

## Alise par l'ENT ou par Pronote

Papillon ne propose aujourd'hui que la connexion par identifiant, mot de passe et numéro de site, sur `webparent.paiementdp.com`. Après cette connexion, sa bibliothèque `alise-api` n'utilise plus que le cookie de session `PHPSESSID`. Une session ouverte autrement devrait donc suffire pour lire solde, historique, réservations, menu et QR code. **Vérifié le 16 décembre 2026 avec le compte de l'utilisateur pour le solde**, par l'ENT. Les autres pages restent à relever, car Alise a changé de présentation et les repères d'`alise-api` 0.2.5 ne trouvent plus le solde.

Ordre proposé à l'utilisateur :

1. **Par Pronote :** Index Éducation documente un lien vers l'espace famille Alise sans seconde authentification, si l'établissement est hébergé et a activé la délégation. La documentation cite les parents et les enseignants, pas les élèves.
2. **Par l'ENT :** l'utilisateur se connecte à son ENT dans la fenêtre `papillon-ent` et ouvre Alise depuis son portail.
3. **Par identifiants Alise :** la méthode actuelle de Papillon, toujours disponible.

Pour 1 et 2, la fenêtre web reconnaît l'arrivée sur le domaine Alise et transmet uniquement le cookie de ce domaine à l'appli, par le canal privé. Quand la session expire, l'appli ne conserve pas de mot de passe : elle rouvre la fenêtre, où la session ENT peut encore être valide. Le nom renvoyé par Alise est affiché pour confirmation avant de lier la carte au compte.

L'Alise de l'utilisateur passe par l'ENT de la région Auvergne-Rhône-Alpes : la méthode 2 est donc essayée en premier.

### Page « Utiliser sur mon téléphone »

Demande de l'utilisateur : retrouver dans Papillon PC l'identifiant, le mot de passe et le numéro de site Alise, pour les saisir dans Papillon mobile.

- **Connexion par identifiants :** la page affiche les trois valeurs. Le mot de passe, lu dans le trousseau, est masqué par défaut, révélé sur demande, et la copie est effacée du presse-papiers après 30 secondes.
- **Connexion par l'ENT :** l'appli ne reçoit qu'un cookie, jamais de mot de passe. La page affiche l'identifiant et le numéro de site seulement si Alise les fournit. Pour le mot de passe, elle ouvre la page d'Alise qui permet d'en définir un, si elle existe pour ce type de compte. Sinon, elle indique de demander des identifiants à l'intendance. Elle n'affiche jamais une valeur devinée.

Résultat de l'essai : le lien de l'ENT mène à `webparent.paiementdp.com` et son cookie suffit hors de la fenêtre. Aucune page de mot de passe n'a été repérée sur les pages visitées. Par l'ENT, la page dira donc de demander des identifiants à l'intendance.

La fenêtre ENT oublie tout à sa fermeture par défaut. Une option « Rester connecté à l'ENT » garde sa session dans un dossier propre au compte, lisible par lui seul.

Source : https://docs.index-education.com/docs_en/en-pronote-support-page-464-1850-arc-en-self.php

## Données et sécurité

- Jetons et mots de passe dans le trousseau du système : Secret Service sous Linux, Gestionnaire d'identifiants sous Windows, Trousseau sous macOS. Sans trousseau disponible, l'utilisateur est prévenu et se reconnecte à chaque lancement.
- Les données scolaires restent sur l'ordinateur. Les échanges se font avec les services connectés et, sans donnée personnelle, avec les sources de fonds d'écran.
- Aucun jeton ni nom d'élève dans les journaux.
- Le contenu HTML venu des services (devoirs, messages, actualités) est converti en texte mis en forme ; aucun script n'est exécuté.

## Erreurs

Chaque erreur dit ce qui s'est passé et quoi faire : hors ligne, service indisponible, reconnexion nécessaire, adresse IP suspendue, réponse inattendue. Les données en cache restent affichées avec leur date.

## Tests

- Tests unitaires : moyennes, horaires, coordination des connexions, conversion des données.
- Chaque service est testé sur des réponses enregistrées et anonymisées, sans réseau.
- Le service de démonstration fait tourner toute l'interface sans compte.
- Objectif de fluidité : l'accueil animé suit la fréquence de l'écran sur le PC de l'utilisateur, vérifié à chaque étape.
- Compilation et tests automatiques sous Linux, Windows et macOS.
- Cloisonnement : des tests vérifient qu'aucune donnée, aucun fond ni aucune carte ne passe d'un compte à l'autre.
- Essais réels : Pronote et Alise avec les comptes de l'utilisateur. Les autres services demandent des comptes de test ; un service jamais essayé en vrai sera marqué « expérimental ».

## Ordre de construction

Une seule version publique, construite par étapes utilisables. Chaque étape a son propre plan.

1. **Socle et maquette vivante :** espace de travail, design system, navigation, Accueil, Cours, Tâches, Notes, changement de compte et personnalisation, avec plusieurs comptes de démonstration.
2. **Pronote avec ENT :** connexion, stockage, synchronisation, toutes les rubriques que Pronote propose, puis Alise, avancé ici car il partage la fenêtre ENT.
3. **EcoleDirecte et Skolengo.**
4. **Cantine et supérieur :** Turboself, ARD, Izly, Multi, Appscho, iCal.
5. **Finitions et distribution :** recherche, notifications, langues, installateurs. La signature des applications Windows et macOS demande des comptes développeur payants ; sans eux, le système affiche un avertissement à l'installation.

## Laissé au constructeur

Découpage interne des modules, bibliothèques Rust secondaires, schéma exact de la base, et choix entre étendre `libellule` ou porter la bibliothèque TypeScript `pawnote`, toutes deux sous GPL-3.0 ou ultérieure.
