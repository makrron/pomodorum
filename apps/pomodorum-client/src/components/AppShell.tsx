import type { ReactNode } from "react";
import {
  BarChart2,
  BookOpen,
  CalendarDays,
  CheckSquare,
  Clock,
  FileUp,
  Moon,
  PictureInPicture2,
  PlusCircle,
  Search,
  Settings,
  Sun,
  Tag,
} from "lucide-react";

import { useI18n } from "../lib/i18n";
import { usePomodorumStore, type MainView } from "../store/usePomodorumStore";

interface AppShellProps {
  children: ReactNode;
}

export function AppShell({ children }: AppShellProps) {
  const activeView = usePomodorumStore((s) => s.activeView);
  const setActiveView = usePomodorumStore((s) => s.setActiveView);
  const setCategoriesModalOpen = usePomodorumStore(
    (s) => s.setCategoriesModalOpen,
  );
  const setQuickCaptureOpen = usePomodorumStore((s) => s.setQuickCaptureOpen);
  const setCommandPaletteOpen = usePomodorumStore(
    (s) => s.setCommandPaletteOpen,
  );
  const setImportPlanModalOpen = usePomodorumStore(
    (s) => s.setImportPlanModalOpen,
  );
  const agendaItems = usePomodorumStore((s) => s.agendaItems);
  const darkMode = usePomodorumStore((s) => s.darkMode);
  const toggleDarkMode = usePomodorumStore((s) => s.toggleDarkMode);
  const toggleMiniTimer = usePomodorumStore((s) => s.toggleMiniTimer);
  const snapshot = usePomodorumStore((s) => s.snapshot);
  const { t } = useI18n();

  const isRunning =
    snapshot.phase !== "idle" && snapshot.phase !== "reflecting";

  const pendingAgendaCount = agendaItems.filter(
    (i) => i.triage_status === "pending",
  ).length;

  const navItems: { id: MainView; label: string; icon: typeof Clock }[] = [
    { id: "focus", label: t("nav.focus"), icon: Clock },
    { id: "agenda", label: t("nav.agenda"), icon: CalendarDays },
    { id: "tasks", label: t("nav.tasks"), icon: CheckSquare },
    { id: "analytics", label: t("nav.analytics"), icon: BarChart2 },
    { id: "notes", label: t("nav.notes"), icon: BookOpen },
  ];

  return (
    <div className={darkMode ? "dark h-full" : "h-full"}>
      <div className="flex h-full flex-col bg-[var(--bg-canvas)] text-[var(--text-primary)] md:flex-row">
        {/* Rail izquierdo Desktop estilo Session */}
        <aside className="hidden w-14 shrink-0 flex-col items-center justify-between border-r border-[var(--border-subtle)] bg-[var(--bg-rail)] py-4 md:flex">
          <div className="flex flex-col items-center gap-3">
            {navItems.map((item) => {
              const Icon = item.icon;
              const active = activeView === item.id;
              return (
                <button
                  key={item.id}
                  type="button"
                  onClick={() => setActiveView(item.id)}
                  title={item.label}
                  aria-label={item.label}
                  className={`relative flex flex-col items-center justify-center rounded-xl p-2 transition ${
                    active
                      ? "bg-[var(--bg-elevated)] text-[var(--text-primary)]"
                      : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                  }`}
                >
                  <Icon
                    className={`h-5 w-5 ${
                      item.id === "focus" && isRunning
                        ? "text-[var(--accent-focus)]"
                        : ""
                    }`}
                  />
                  {item.id === "agenda" && pendingAgendaCount > 0 && (
                    <span className="tabular-nums absolute -top-0.5 -right-0.5 flex h-4 min-w-4 items-center justify-center rounded-full bg-[var(--accent-focus)] px-1 text-[9px] font-bold text-white">
                      {pendingAgendaCount}
                    </span>
                  )}
                  {item.id === "focus" && isRunning && (
                    <span className="tabular-nums mt-1 text-[10px] font-semibold text-[var(--text-primary)]">
                      {snapshot.formatted_remaining}
                    </span>
                  )}
                </button>
              );
            })}

            <button
              type="button"
              onClick={() => setCategoriesModalOpen(true)}
              title={t("nav.categories")}
              aria-label={t("nav.categories")}
              className="flex items-center justify-center rounded-xl p-2 text-[var(--text-secondary)] transition hover:text-[var(--text-primary)]"
            >
              <Tag className="h-5 w-5" />
            </button>

            <button
              type="button"
              onClick={() => setCommandPaletteOpen(true)}
              title={`${t("cmdPalette.title")} (Ctrl/Cmd + K)`}
              aria-label={t("cmdPalette.title")}
              className="flex items-center justify-center rounded-xl p-2 text-[var(--text-secondary)] transition hover:text-[var(--accent-focus)]"
            >
              <Search className="h-5 w-5" />
            </button>

            <button
              type="button"
              onClick={() => setQuickCaptureOpen(true)}
              title={t("nav.quickCapture")}
              aria-label={t("nav.quickCapture")}
              className="flex items-center justify-center rounded-xl p-2 text-[var(--text-secondary)] transition hover:text-[var(--accent-focus)]"
            >
              <PlusCircle className="h-5 w-5" />
            </button>

            <button
              type="button"
              onClick={() => setImportPlanModalOpen(true, "import")}
              title={t("nav.importPlan")}
              aria-label={t("nav.importPlan")}
              className="flex items-center justify-center rounded-xl p-2 text-[var(--text-secondary)] transition hover:text-[var(--accent-focus)]"
            >
              <FileUp className="h-5 w-5" />
            </button>
          </div>

          <div className="flex flex-col items-center gap-3">
            <button
              type="button"
              onClick={() => void toggleMiniTimer()}
              title={t("nav.miniTimer")}
              aria-label={t("nav.miniTimer")}
              className="flex items-center justify-center rounded-xl p-2 text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
            >
              <PictureInPicture2 className="h-4 w-4" />
            </button>

            <button
              type="button"
              onClick={toggleDarkMode}
              title={t("nav.toggleTheme")}
              aria-label={t("nav.toggleTheme")}
              className="flex items-center justify-center rounded-xl p-2 text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
            >
              {darkMode ? (
                <Sun className="h-4 w-4" />
              ) : (
                <Moon className="h-4 w-4" />
              )}
            </button>

            <button
              type="button"
              onClick={() => setActiveView("settings")}
              title={t("nav.settings")}
              aria-label={t("nav.settings")}
              className={`flex items-center justify-center rounded-xl p-2 transition ${
                activeView === "settings"
                  ? "bg-[var(--bg-elevated)] text-[var(--text-primary)]"
                  : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
              }`}
            >
              <Settings className="h-5 w-5" />
            </button>
          </div>
        </aside>

        {/* Barra superior de utilidades en ventana estrecha (< md) */}
        <header className="flex shrink-0 items-center justify-between gap-2 border-b border-[var(--border-subtle)] bg-[var(--bg-rail)] px-3 py-1.5 md:hidden">
          <div className="flex items-center gap-1">
            <button
              type="button"
              onClick={() => setQuickCaptureOpen(true)}
              title={t("nav.quickCapture")}
              aria-label={t("nav.quickCapture")}
              className="flex items-center justify-center rounded-lg p-1.5 text-[var(--text-secondary)] hover:bg-[var(--bg-elevated)] hover:text-[var(--accent-focus)]"
            >
              <PlusCircle className="h-4 w-4" />
            </button>
            <button
              type="button"
              onClick={() => setCommandPaletteOpen(true)}
              title={`${t("cmdPalette.title")} (Ctrl/Cmd + K)`}
              aria-label={t("cmdPalette.title")}
              className="flex items-center justify-center rounded-lg p-1.5 text-[var(--text-secondary)] hover:bg-[var(--bg-elevated)] hover:text-[var(--accent-focus)]"
            >
              <Search className="h-4 w-4" />
            </button>
            <button
              type="button"
              onClick={() => setImportPlanModalOpen(true, "import")}
              title={t("nav.importPlan")}
              aria-label={t("nav.importPlan")}
              className="flex items-center justify-center rounded-lg p-1.5 text-[var(--text-secondary)] hover:bg-[var(--bg-elevated)] hover:text-[var(--accent-focus)]"
            >
              <FileUp className="h-4 w-4" />
            </button>
            <button
              type="button"
              onClick={() => setCategoriesModalOpen(true)}
              title={t("nav.categories")}
              aria-label={t("nav.categories")}
              className="flex items-center justify-center rounded-lg p-1.5 text-[var(--text-secondary)] hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)]"
            >
              <Tag className="h-4 w-4" />
            </button>
          </div>
          <div className="flex items-center gap-1">
            {isRunning && (
              <span className="tabular-nums rounded-full bg-[var(--accent-focus)]/15 px-2 py-0.5 text-[11px] font-semibold text-[var(--accent-focus)]">
                {snapshot.formatted_remaining}
              </span>
            )}
            <button
              type="button"
              onClick={() => void toggleMiniTimer()}
              title={t("nav.miniTimer")}
              aria-label={t("nav.miniTimer")}
              className="flex items-center justify-center rounded-lg p-1.5 text-[var(--text-secondary)] hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)]"
            >
              <PictureInPicture2 className="h-4 w-4" />
            </button>
            <button
              type="button"
              onClick={toggleDarkMode}
              title={t("nav.toggleTheme")}
              aria-label={t("nav.toggleTheme")}
              className="flex items-center justify-center rounded-lg p-1.5 text-[var(--text-secondary)] hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)]"
            >
              {darkMode ? (
                <Sun className="h-4 w-4" />
              ) : (
                <Moon className="h-4 w-4" />
              )}
            </button>
          </div>
        </header>

        {/* Contenido principal */}
        <main className="min-h-0 flex-1 overflow-y-auto pb-16 md:pb-0">
          {children}
        </main>

        {/* Barra inferior móvil */}
        <nav
          className="fixed right-0 bottom-0 left-0 z-30 flex border-t border-[var(--border-subtle)] bg-[var(--bg-rail)] pb-[env(safe-area-inset-bottom)] md:hidden"
          aria-label={t("nav.mobileLabel")}
        >
          {navItems.map((item) => {
            const Icon = item.icon;
            const active = activeView === item.id;
            return (
              <button
                key={item.id}
                type="button"
                onClick={() => setActiveView(item.id)}
                className={`flex min-h-[52px] flex-1 flex-col items-center justify-center gap-0.5 text-[10px] font-medium ${
                  active
                    ? "text-[var(--accent-focus)]"
                    : "text-[var(--text-secondary)]"
                }`}
              >
                <Icon className="h-4 w-4" />
                {item.label}
              </button>
            );
          })}
          <button
            type="button"
            onClick={() => setActiveView("settings")}
            className={`flex min-h-[52px] flex-1 flex-col items-center justify-center gap-0.5 text-[10px] font-medium ${
              activeView === "settings"
                ? "text-[var(--accent-focus)]"
                : "text-[var(--text-secondary)]"
            }`}
          >
            <Settings className="h-4 w-4" />
            {t("nav.settings")}
          </button>
        </nav>
      </div>
    </div>
  );
}
