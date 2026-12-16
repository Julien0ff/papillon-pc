/// Aucun message ne contient de jeton, d'identifiant ou de réponse brute du serveur.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum PronoteError {
    #[error("Pronote ne reconnaît plus cet appareil. Reconnecte-toi avec ton ENT.")]
    Credentials,
    #[error("La session Pronote a expiré.")]
    SessionExpired,
    #[error("Pronote a suspendu ton adresse internet pour quelques minutes. Papillon réessaiera plus tard.")]
    IpSuspended,
    #[error("Pronote refuse l'accès à cette page.")]
    AccessDenied,
    #[error("Ce compte Pronote est désactivé. Vois ça avec ton établissement.")]
    Disabled,
    #[error("Le Pronote de ton établissement est indisponible pour l'instant.")]
    Unavailable,
    #[error("Impossible de joindre Pronote. Vérifie ta connexion internet.")]
    Offline,
    #[error(
        "Pronote demande une vérification que Papillon PC ne gère pas encore. Fais-la sur le site de Pronote, puis reconnecte-toi."
    )]
    UnsupportedCheck,
    #[error("Cette conversation n'est plus dans Pronote.")]
    ThreadGone,
    #[error(
        "Papillon n'arrive pas à distinguer deux éléments identiques. Rien n'a été envoyé : passe par le site de Pronote."
    )]
    Ambiguous,
    #[error("Pronote ne retrouve plus cet élément. Il a peut-être été retiré.")]
    ItemGone,
    #[error("Ce fichier est trop gros pour Papillon PC. Ouvre-le sur le site de Pronote.")]
    TooBig,
    #[error("Pronote a répondu quelque chose d'inattendu ({0}).")]
    Protocol(&'static str),
}
