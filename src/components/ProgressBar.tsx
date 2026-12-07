import { cn } from "@/lib/utils";

interface ProgressBarProps {
  /** 0–100, borné. */
  value: number;
  label: string;
  className?: string;
}

/** Barre de progression accessible (role `progressbar`) : piste 8 px, remplissage `--primary`. */
export function ProgressBar({ value, label, className }: ProgressBarProps) {
  const pct = Math.min(100, Math.max(0, Math.round(value)));
  return (
    <div
      role="progressbar"
      aria-label={label}
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={pct}
      className={cn("h-2 w-full overflow-hidden rounded-full bg-muted", className)}
    >
      <div
        className="h-full rounded-full bg-primary transition-[width] duration-300"
        style={{ width: `${pct}%` }}
      />
    </div>
  );
}
