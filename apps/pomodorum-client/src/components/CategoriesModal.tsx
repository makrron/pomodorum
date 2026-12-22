import { useState } from "react";
import { Archive, Search, X } from "lucide-react";

import { useI18n } from "../lib/i18n";
import { CATEGORY_SWATCHES } from "../lib/types";
import { useDismiss } from "../lib/useDismiss";
import { usePomodorumStore } from "../store/usePomodorumStore";

export function CategoriesModal() {
  const open = usePomodorumStore((s) => s.categoriesModalOpen);
  const setOpen = usePomodorumStore((s) => s.setCategoriesModalOpen);
  const categories = usePomodorumStore((s) => s.categories);
  const createCategory = usePomodorumStore((s) => s.createCategory);
  const archiveCategory = usePomodorumStore((s) => s.archiveCategory);
  const { t } = useI18n();

  useDismiss(open, () => setOpen(false));

  const [search, setSearch] = useState("");
  const [creating, setCreating] = useState(false);
  const [name, setName] = useState("");
  const [color, setColor] = useState<string>(CATEGORY_SWATCHES[0]);
  const [mins, setMins] = useState(25);

  if (!open) return null;

  const filtered = categories.filter((c) =>
    c.name.toLowerCase().includes(search.toLowerCase()),
  );

  const handleCreate = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!name.trim()) return;
    await createCategory(name.trim(), color, mins);
    setName("");
    setCreating(false);
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/55 px-4 backdrop-blur-xs"
      role="dialog"
      aria-modal="true"
      aria-label={t("categories.title")}
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) setOpen(false);
      }}
    >
      <div className="flex max-h-[82vh] w-full max-w-md flex-col rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-6 shadow-2xl">
        <div className="flex items-center justify-between">
          <h2 className="text-xl font-semibold text-[var(--text-primary)]">
            {t("categories.title")}
          </h2>
          <button
            type="button"
            onClick={() => setOpen(false)}
            aria-label={t("common.close")}
            className="flex h-8 w-8 items-center justify-center rounded-full bg-[var(--bg-elevated)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="relative mt-4">
          <Search className="absolute top-1/2 left-3 h-3.5 w-3.5 -translate-y-1/2 text-[var(--text-secondary)]" />
          <input
            type="text"
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            placeholder={t("categories.search")}
            className="min-h-[38px] w-full rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] pr-3 pl-9 text-sm text-[var(--text-primary)] focus:border-[var(--accent-focus)] focus:outline-none"
          />
        </div>

        <ul className="mt-4 flex-1 divide-y divide-[var(--border-subtle)] overflow-y-auto">
          {filtered.map((cat) => (
            <li
              key={cat.id}
              className="flex items-center justify-between py-2.5 text-sm"
            >
              <div className="flex items-center gap-3">
                <span
                  className="h-2.5 w-2.5 rounded-full"
                  style={{ backgroundColor: cat.color_hex }}
                />
                <span className="font-medium text-[var(--text-primary)]">
                  {cat.name}
                </span>
              </div>
              <div className="flex items-center gap-3">
                <span className="tabular-nums text-xs text-[var(--text-secondary)]">
                  {cat.default_duration_mins}m
                </span>
                <button
                  type="button"
                  onClick={() => void archiveCategory(cat.id)}
                  aria-label={`Archivar ${cat.name}`}
                  className="rounded p-1 text-[var(--text-secondary)] hover:text-[var(--accent-focus)]"
                >
                  <Archive className="h-3.5 w-3.5" />
                </button>
              </div>
            </li>
          ))}
        </ul>

        {creating ? (
          <form onSubmit={handleCreate} className="mt-4 space-y-3 border-t border-[var(--border-subtle)] pt-4">
            <div className="flex gap-2">
              <input
                type="text"
                autoFocus
                value={name}
                onChange={(e) => setName(e.target.value)}
                placeholder={t("categories.namePlaceholder")}
                className="min-h-[38px] flex-1 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-3 text-sm text-[var(--text-primary)]"
              />
              <input
                type="number"
                min={1}
                max={180}
                value={mins}
                onChange={(e) => setMins(Number(e.target.value) || 25)}
                className="tabular-nums min-h-[38px] w-20 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-2 text-sm text-[var(--text-primary)]"
              />
            </div>
            <div className="flex items-center justify-between">
              <div className="flex gap-1.5">
                {CATEGORY_SWATCHES.map((swatch) => (
                  <button
                    key={swatch}
                    type="button"
                    onClick={() => setColor(swatch)}
                    className={`h-6 w-6 rounded-full ${
                      color === swatch ? "ring-2 ring-white ring-offset-2 ring-offset-[var(--bg-surface)]" : ""
                    }`}
                    style={{ backgroundColor: swatch }}
                  />
                ))}
              </div>
              <button
                type="submit"
                className="rounded-full bg-[var(--accent-focus)] px-4 py-1.5 text-xs font-semibold text-white"
              >
                {t("categories.save")}
              </button>
            </div>
          </form>
        ) : (
          <button
            type="button"
            onClick={() => setCreating(true)}
            className="mt-5 min-h-[42px] w-full rounded-full bg-[var(--accent-focus)] text-xs font-semibold tracking-wider text-white uppercase"
          >
            {t("categories.addNew")}
          </button>
        )}
      </div>
    </div>
  );
}
