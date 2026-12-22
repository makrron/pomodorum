import { useI18n } from "../lib/i18n";

interface BreathingOverlayProps {
  formattedRemaining: string;
  remainingMs: number;
  breathingTotalMs: number;
  intention: string;
  accentColor: string;
  onSkip: () => void;
  onCancel: () => void;
}

export function BreathingOverlay({
  formattedRemaining,
  remainingMs,
  breathingTotalMs,
  intention,
  accentColor,
  onSkip,
  onCancel,
}: BreathingOverlayProps) {
  const { t } = useI18n();
  const totalMs = Math.max(1, breathingTotalMs);
  const elapsed = Math.max(0, totalMs - remainingMs);
  const step = Math.min(3, Math.floor((elapsed * 3) / totalMs) + 1);

  return (
    <div
      className="fixed inset-0 z-50 flex flex-col items-center justify-between px-6 py-10 text-white transition-colors"
      style={{ backgroundColor: accentColor }}
      role="dialog"
      aria-modal="true"
      aria-label={t("breathing.aria")}
    >
      <div className="flex flex-col items-center">
        <p className="text-lg font-medium tracking-tight">
          {t("breathing.breatheIn")}{" "}
          <span className="tabular-nums text-xs opacity-85">{step}/3</span>
        </p>
        <span className="tabular-nums mt-1 text-xs opacity-75">
          {formattedRemaining}
        </span>
      </div>

      <div className="flex flex-1 items-center justify-center">
        <div className="breathe-sphere h-44 w-44 rounded-full shadow-2xl" />
      </div>

      <div className="flex w-full max-w-xs flex-col items-center gap-2.5">
        <button
          type="button"
          onClick={onSkip}
          className="min-h-[40px] w-full rounded-full bg-black/25 px-6 text-xs font-semibold tracking-wider text-white uppercase transition hover:bg-black/35"
        >
          {t("breathing.skip")}
        </button>
        <button
          type="button"
          onClick={onCancel}
          className="min-h-[40px] w-full rounded-full border border-white/80 bg-transparent px-6 text-xs font-semibold tracking-wider text-white uppercase transition hover:bg-white/10"
        >
          {t("breathing.cancel")}
        </button>
        {intention && (
          <p className="mt-2 text-center text-xs text-white/90">
            {t("breathing.prepare", { intention })}
          </p>
        )}
      </div>
    </div>
  );
}
