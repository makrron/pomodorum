import { useEffect, useRef, useState } from "react";
import { Check, ChevronDown } from "lucide-react";

import { useDismiss } from "../lib/useDismiss";

export interface SessionSelectOption<T extends string = string> {
  value: T;
  label: string;
  dotColor?: string;
  meta?: string;
}

export interface SessionSelectProps<T extends string = string> {
  value: T;
  options: SessionSelectOption<T>[];
  onChange: (value: T) => void;
  ariaLabel?: string;
  placeholder?: string;
  align?: "left" | "right" | "center";
  className?: string;
  buttonClassName?: string;
  menuClassName?: string;
  disabled?: boolean;
}

export function SessionSelect<T extends string = string>({
  value,
  options,
  onChange,
  ariaLabel,
  placeholder,
  align = "left",
  className,
  buttonClassName,
  menuClassName,
  disabled = false,
}: SessionSelectProps<T>) {
  const [open, setOpen] = useState(false);
  const [activeIndex, setActiveIndex] = useState(0);
  const containerRef = useRef<HTMLDivElement | null>(null);

  useDismiss(open, () => setOpen(false), containerRef);

  const selectedIndex = options.findIndex((opt) => opt.value === value);
  const selectedOption = selectedIndex >= 0 ? options[selectedIndex] : undefined;

  useEffect(() => {
    if (open) {
      setActiveIndex(selectedIndex >= 0 ? selectedIndex : 0);
    }
  }, [open, selectedIndex]);

  const alignClass =
    align === "right"
      ? "right-0"
      : align === "center"
        ? "left-1/2 -translate-x-1/2"
        : "left-0";

  const selectAt = (index: number) => {
    const opt = options[index];
    if (!opt) return;
    onChange(opt.value);
    setOpen(false);
  };

  return (
    <div ref={containerRef} className={`relative ${className ?? ""}`}>
      <button
        type="button"
        disabled={disabled}
        aria-label={ariaLabel}
        aria-haspopup="listbox"
        aria-expanded={open}
        onClick={() => setOpen((v) => !v)}
        onKeyDown={(e) => {
          if (disabled || options.length === 0) return;
          if (e.key === "ArrowDown") {
            e.preventDefault();
            if (!open) {
              setOpen(true);
            } else {
              setActiveIndex((idx) => (idx + 1) % options.length);
            }
          } else if (e.key === "ArrowUp") {
            e.preventDefault();
            if (!open) {
              setOpen(true);
            } else {
              setActiveIndex((idx) => (idx - 1 + options.length) % options.length);
            }
          } else if ((e.key === "Enter" || e.key === " ") && open) {
            e.preventDefault();
            selectAt(activeIndex);
          } else if (e.key === "Escape" && open) {
            e.preventDefault();
            setOpen(false);
          }
        }}
        className={`inline-flex items-center justify-between gap-2 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 text-xs font-medium text-[var(--text-primary)] transition hover:bg-[var(--bg-elevated)] focus:border-[var(--accent-focus)] focus:outline-none disabled:opacity-50 ${buttonClassName ?? ""}`}
      >
        <span className="flex min-w-0 items-center gap-2">
          {selectedOption?.dotColor && (
            <span
              className="h-2 w-2 shrink-0 rounded-full"
              style={{ backgroundColor: selectedOption.dotColor }}
            />
          )}
          <span className="truncate">
            {selectedOption?.label ?? placeholder ?? ""}
          </span>
        </span>
        <ChevronDown
          className={`h-3.5 w-3.5 shrink-0 opacity-70 transition-transform ${
            open ? "rotate-180" : ""
          }`}
        />
      </button>

      {open && (
        <div
          role="listbox"
          aria-label={ariaLabel}
          className={`absolute z-50 mt-1.5 max-h-60 min-w-full overflow-y-auto rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-1.5 shadow-xl ${alignClass} ${menuClassName ?? ""}`}
        >
          {options.map((opt, idx) => {
            const isSelected = opt.value === value;
            const isHighlighted = idx === activeIndex;
            return (
              <button
                key={opt.value}
                type="button"
                role="option"
                aria-selected={isSelected}
                onMouseEnter={() => setActiveIndex(idx)}
                onClick={() => selectAt(idx)}
                className={`flex w-full items-center gap-2.5 rounded-lg px-2.5 py-1.5 text-left text-xs text-[var(--text-primary)] transition hover:bg-[var(--bg-elevated)] ${
                  isSelected || isHighlighted ? "bg-[var(--bg-elevated)]" : ""
                }`}
              >
                {opt.dotColor && (
                  <span
                    className="h-2.5 w-2.5 shrink-0 rounded-full"
                    style={{ backgroundColor: opt.dotColor }}
                  />
                )}
                <span className="flex-1 truncate">{opt.label}</span>
                {opt.meta && (
                  <span className="tabular-nums shrink-0 text-[10px] text-[var(--text-secondary)]">
                    {opt.meta}
                  </span>
                )}
                {isSelected && (
                  <Check className="h-3.5 w-3.5 shrink-0 text-[var(--accent-focus)]" />
                )}
              </button>
            );
          })}
        </div>
      )}
    </div>
  );
}
