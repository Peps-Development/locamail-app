/**
 * Machine d'état d'onboarding (LOT-10) : décide quel écran M0 afficher.
 *
 * Logique pure, sans React ni IPC, pour être testée isolément. Les sondes IPC
 * qui l'alimentent vivent dans `useOnboardingProbe` (`src/routes.tsx`).
 */
import { Download, LayoutDashboard, Mail, Settings, type LucideIcon } from "lucide-react";
import type { AccountInfo, InstallState } from "@/ipc";

export type ScreenId = "onboarding" | "connect" | "dashboard" | "settings";

/**
 * Ordre d'affichage dans la barre latérale (= ordre du parcours). L'écran M1
 * `settings` est atteint par navigation libre uniquement — jamais par
 * `resolveScreen` (pas d'étape de machine d'onboarding associée).
 *
 * Hotfix LOT-V2-03e (constat utilisateur) : les onglets « Règles » et
 * « Journal » sont retirés de la barre latérale pour en réduire le nombre.
 * « Règles » n'a plus d'écran routé du tout (le backend et les données de
 * règles restent inchangés, `src/screens/Rules.tsx` reste présent mais
 * non routé — voir HANDOFF). « Journal » est désormais une section de
 * l'écran « Réglages » (`src/screens/Settings.tsx`), pas un onglet séparé.
 */
export const SCREEN_ORDER: readonly ScreenId[] = ["onboarding", "connect", "dashboard", "settings"];

/**
 * Une icône lucide par entrée de la barre latérale (D-021, REQ-055) : seule
 * image de l'entrée quand le menu est replié en rail ; devant le libellé quand
 * il est déplié. Décorative : le nom écrit de l'entrée reste le nom accessible.
 */
export const SCREEN_ICONS: Record<ScreenId, LucideIcon> = {
  onboarding: Download,
  connect: Mail,
  dashboard: LayoutDashboard,
  settings: Settings,
};

/** Faits connus au démarrage ; `null` = inconnu (commande indisponible ou en échec). */
export interface OnboardingFacts {
  install: InstallState | null;
  account: AccountInfo | null;
  /**
   * `true` si au moins une récupération de mails a déjà eu lieu. Pas de
   * drapeau backend dédié pour cela (contrat IPC figé, `src/ipc.ts`) : le
   * fait appelant (`useInitialScreen`, `src/routes.tsx`) le dérive de deux
   * indices indirects combinés par OU (`get_classifications` non vide, ou
   * `get_write_gate().simulation_count > 0` — voir le commentaire détaillé
   * sur `useInitialScreen`, re-revue H-02) — déjà réduit à un booléen ferme
   * ici, jamais `null`.
   */
  retrieved: boolean;
}

/** L'IA est installée quand la dernière étape (`gpu`) est terminée. */
export function isInstalled(install: InstallState | null): boolean {
  return install?.step === "gpu" && install.status === "done";
}

/**
 * IA installée ? → boîte connectée (hors reconnexion) ET mails déjà
 * récupérés au moins une fois ? → tableau de bord. Depuis la V2 (REQ-007
 * retiré), plus de config à importer avant la connexion.
 *
 * Hotfix LOT-V2-03d (revue LOT-V2-03c, H-02 non renoncé) : les onglets de la
 * barre latérale SONT les étapes du parcours guidé (REQ-033) — plus un
 * unique écran qui les enchaînait. Tant que l'installation n'est pas
 * terminée → onglet « Installation » (clic 1/3). Une fois installée, et
 * tant que tout n'est pas acquis (boîte non connectée, session expirée —
 * `needs_reconnect`, REQ-010 — ou jamais encore récupérée) → onglet
 * « Connexion Gmail », qui porte lui-même les clics 2/3 et 3/3. Seul le cas
 * où tout est acquis (connectée ET déjà récupérée) ouvre le tableau de bord.
 * Tout fait inconnu renvoie à l'étape la plus en amont (choix prudent).
 */
export function resolveScreen({ install, account, retrieved }: OnboardingFacts): ScreenId {
  if (!isInstalled(install)) return "onboarding";
  if (account?.status === "connected" && retrieved) return "dashboard";
  return "connect";
}
