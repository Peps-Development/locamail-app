import { useRef, useState } from "react";
import type { ClassifiedEmail } from "@/ipc";
import { isUncertain, type ModelCategory } from "@/lib/categories";
import { CategoryBadge } from "@/components/CategoryBadge";
import { menuPanelClass } from "@/components/menuStyles";
import { useOutsideClick } from "@/lib/useOutsideClick";
import { cn } from "@/lib/utils";
import { MoveCategoryOptions } from "./MoveMenu";
import { NotSureBadge } from "./NotSureBadge";
import { PlainText } from "./PlainText";
import { formatRelativeDate } from "./relativeDate";
import { senderDisplayName } from "./senderDisplayName";
import { dashboardStrings as t } from "./strings";

/**
 * Liste des mails d'une boîte (REQ-048/049, étape 2). Ligne courte :
 * expéditeur (gras si non ouvert) · catégorie fine en libellé texte ou
 * « Pas sûr » · date relative, puis sujet — résumé une phrase tronqué. Plus
 * de liste d'actions ni de `CategorySelect` permanent sur la ligne
 * (AC-V2-103) : la correction se fait via clic droit (menu contextuel,
 * ci-dessous), glisser-déposer vers une boîte (`BoxNav`), ou le panneau de
 * lecture (`MoveMenu`).
 *
 * Navigation clavier (WCAG 2.1.1/2.4.7) : listbox à tabindex itinérant
 * (`role="listbox"`/`role="option"`), ↑/↓ déplacent le focus ET la sélection
 * (panneau de lecture mis à jour immédiatement, comme un client mail
 * natif) ; Entrée confirme la sélection de la ligne focalisée (redondant
 * avec ↑/↓ mais couvre le cas où le focus a été posé par Tab plutôt que par
 * une flèche). `focusedIndex` n'est jamais resynchronisé par un effet sur un
 * tableau qui change de référence à chaque rendu (`filterBox` du parent) —
 * l'appelant force un remount via `key={box}` au changement de boîte, et
 * l'index est simplement borné (`clamp`) au rendu si la boîte se vide.
 */
export function MailList({
  items,
  boxLabel,
  openedIds,
  selectedId,
  onSelect,
  onMove,
}: {
  items: readonly ClassifiedEmail[];
  boxLabel: string;
  openedIds: ReadonlySet<string>;
  selectedId: string | null;
  onSelect: (gmailId: string) => void;
  onMove: (gmailId: string, category: ModelCategory) => void;
}) {
  const [focusedIndex, setFocusedIndex] = useState(0);
  const [menuForId, setMenuForId] = useState<string | null>(null);
  const [draggingId, setDraggingId] = useState<string | null>(null);
  const menuRef = useRef<HTMLDivElement>(null);
  useOutsideClick(menuRef, menuForId !== null, () => setMenuForId(null));

  const clampedIndex = items.length === 0 ? -1 : Math.min(focusedIndex, items.length - 1);

  if (items.length === 0) {
    return (
      <p className="min-w-[16rem] flex-1 px-5 py-7 text-base text-muted-foreground">
        {t.videBoite(boxLabel)}
      </p>
    );
  }

  function select(index: number) {
    setFocusedIndex(index);
    const mail = items[index];
    if (mail) onSelect(mail.gmail_id);
  }

  return (
    <div
      role="listbox"
      aria-label={boxLabel}
      className="flex min-h-0 min-w-0 flex-1 flex-col overflow-y-auto"
      onKeyDown={(e) => {
        if (e.key === "ArrowDown") {
          e.preventDefault();
          select(Math.min(clampedIndex + 1, items.length - 1));
        } else if (e.key === "ArrowUp") {
          e.preventDefault();
          select(Math.max(clampedIndex - 1, 0));
        } else if (e.key === "Enter") {
          e.preventDefault();
          select(clampedIndex);
        }
      }}
    >
      {items.map((mail, index) => {
        const category = mail.classification.category;
        const unread = !openedIds.has(mail.gmail_id);
        const isSelected = mail.gmail_id === selectedId;
        return (
          <div
            key={mail.gmail_id}
            role="option"
            aria-selected={isSelected}
            tabIndex={index === clampedIndex ? 0 : -1}
            draggable
            onDragStart={(e) => {
              e.dataTransfer.setData("text/plain", mail.gmail_id);
              e.dataTransfer.effectAllowed = "move";
              setDraggingId(mail.gmail_id);
            }}
            onDragEnd={() => setDraggingId(null)}
            onClick={() => select(index)}
            onFocus={() => setFocusedIndex(index)}
            onContextMenu={(e) => {
              e.preventDefault();
              setMenuForId(mail.gmail_id);
            }}
            className={cn(
              "relative flex shrink-0 cursor-default flex-col gap-0.5 border-b border-border px-5 py-4 text-left transition-colors duration-150 focus-visible:rounded-none focus-visible:outline-offset-[-3px]",
              isSelected
                ? "bg-selected shadow-[inset_3px_0_0_var(--selected-edge)]"
                : "hover:bg-hover",
              mail.gmail_id === draggingId && "opacity-55",
            )}
          >
            <div className="flex items-center justify-between gap-3">
              <PlainText
                value={senderDisplayName(mail.sender)}
                title={mail.sender}
                className={cn(
                  "min-w-0 flex-1 truncate text-base",
                  unread ? "font-bold" : "font-normal",
                )}
              />
              {isUncertain(category) ? (
                <NotSureBadge onPick={(picked) => onMove(mail.gmail_id, picked)} />
              ) : (
                <CategoryBadge category={category} />
              )}
            </div>
            <p className="truncate text-base text-muted-foreground">
              <PlainText value={mail.subject} />
            </p>
            <p className="truncate text-sm text-muted-foreground">
              <span>{formatRelativeDate(mail.date)}</span>
              {" · "}
              <PlainText value={mail.classification.summary} />
            </p>
            {menuForId === mail.gmail_id && (
              <div
                ref={menuRef}
                role="group"
                aria-label={t.deplacerVers}
                className={cn("absolute left-5 top-full mt-1", menuPanelClass)}
              >
                <MoveCategoryOptions
                  exclude={category}
                  onPick={(picked) => {
                    setMenuForId(null);
                    onMove(mail.gmail_id, picked);
                  }}
                />
              </div>
            )}
          </div>
        );
      })}
    </div>
  );
}
