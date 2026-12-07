/** Chaînes FR de l'écran Connexion Gmail (LOT-14). Texte brut uniquement. */
export const connectFr = {
  compte: {
    titre: "Boîte mail",
    aide: "Votre navigateur va s'ouvrir pour vous connecter à Google.",
    connecter: "Connecter ma boîte",
    reconnecter: "Reconnecter ma boîte",
    deconnecter: "Déconnecter",
    enCours: "Connexion en cours dans votre navigateur…",
    connecteeTitre: "Boîte connectée",
    nonConnectee: "Aucune boîte connectée.",
    reconnexionTitre: "Reconnexion nécessaire",
    reconnexion: "L'accès à votre boîte a expiré ou a été retiré. Reconnectez-la pour reprendre.",
    /**
     * Repli sûr pour tout échec `oauth` qui n'est pas un `invalid_grant`
     * reconnu (M2, revue LOT-V2-03) : jamais le détail technique brut de
     * `AppErrorPayload.message` (access_denied, state mismatch, erreur du
     * fournisseur…) ne doit atteindre l'écran.
     */
    connexionEchec: "La connexion à Google n'a pas abouti. Réessayez.",
  },
  /** Écran de reconnexion plein écran (LOT-22.2, REQ-010) — titre : voir `compte.reconnexionTitre`. */
  reconnect: {
    message:
      "Votre accès Gmail a expiré ou a été révoqué. Reconnectez votre boîte pour reprendre le tri.",
    pendant: "Pendant la reconnexion, aucune opération n'est effectuée sur votre boîte.",
  },
} as const;
