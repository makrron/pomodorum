import { pomodorumApi } from "./ipc";
import type { SessionHistoryItem } from "./types";

type NativeSaveTextFn = (
  defaultFilename: string,
  content: string,
  extension: string,
) => Promise<string | null>;

function mapSessionType(item: SessionHistoryItem): string {
  const s = item.session;
  if (s.kind !== "focus") return "rest";
  if (s.status === "abandoned") return "endEarly";
  if (s.actual_duration_ms < s.planned_duration_ms) return "partialFocus";
  return "fullFocus";
}

function downloadBlob(filename: string, content: string, mime: string): void {
  const blob = new Blob([content], { type: mime });
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  document.body.removeChild(a);
  URL.revokeObjectURL(url);
}

/**
 * Saves an exported text file (CSV, JSON, PPF).
 * Uses the native Tauri save dialog in Desktop runtimes (avoiding macOS wry Blob cancellation)
 * and falls back to browser Blob download in web/preview mode.
 */
export async function saveTextFile(
  filename: string,
  content: string,
  mime: string,
  extension: string,
  nativeSave?: NativeSaveTextFn,
): Promise<string | null> {
  const saveFn = nativeSave ?? pomodorumApi.saveTextExport;
  if (saveFn) {
    return saveFn(filename, content, extension);
  }
  downloadBlob(filename, content, mime);
  return filename;
}

function csvCell(value: string): string {
  const escaped = value.replaceAll('"', '""');
  return `"${escaped}"`;
}

export function buildSessionsCsv(items: SessionHistoryItem[]): string {
  const header = [
    "Name",
    "Category",
    "Task",
    "Task ID",
    "Type",
    "Duration (in seconds)",
    "Pauses (in seconds)",
    "Duration (in minutes)",
    "Pauses (in minutes)",
    "Start date",
    "End date",
    "Notes",
  ].join(",");

  const rows = items.map((item) => {
    const s = item.session;
    const durSec = Math.round(s.actual_duration_ms / 1000);
    const pauseSec = Math.round(s.paused_duration_ms / 1000);
    return [
      csvCell(s.intention || (s.kind === "focus" ? "Focus Session" : "Break")),
      csvCell(item.category_name ?? "No category"),
      csvCell(item.task_title ?? ""),
      csvCell(s.task_id ?? ""),
      csvCell(mapSessionType(item)),
      String(durSec),
      String(pauseSec),
      (durSec / 60).toFixed(1),
      (pauseSec / 60).toFixed(1),
      csvCell(new Date(s.started_at_ms).toISOString()),
      csvCell(s.ended_at_ms ? new Date(s.ended_at_ms).toISOString() : ""),
      csvCell(s.notes),
    ].join(",");
  });

  return [header, ...rows].join("\n");
}

export function buildSessionsJson(items: SessionHistoryItem[]): string {
  const payload = items.map((item) => {
    const s = item.session;
    return {
      title: s.intention || (s.kind === "focus" ? "Focus Session" : "Break"),
      type: mapSessionType(item),
      category: s.category_id
        ? {
            id: s.category_id,
            title: item.category_name ?? "Category",
            status: "active",
            hex_color: item.category_color_hex ?? "#DF4848",
          }
        : null,
      task: s.task_id
        ? {
            id: s.task_id,
            title: item.task_title ?? "",
          }
        : null,
      durationSecond: Math.round(s.actual_duration_ms / 1000),
      pauseSecond: Math.round(s.paused_duration_ms / 1000),
      startDate: new Date(s.started_at_ms).toISOString(),
      endDate: s.ended_at_ms ? new Date(s.ended_at_ms).toISOString() : null,
      notes: s.notes,
      focusRating: s.focus_rating,
    };
  });

  return JSON.stringify(payload, null, 2);
}

export async function exportSessionsAsCsv(
  items: SessionHistoryItem[],
  nativeSave?: NativeSaveTextFn,
): Promise<string | null> {
  return saveTextFile(
    `pomodorum-export-${new Date().toISOString().slice(0, 10)}.csv`,
    buildSessionsCsv(items),
    "text/csv;charset=utf-8",
    "csv",
    nativeSave,
  );
}

export async function exportSessionsAsJson(
  items: SessionHistoryItem[],
  nativeSave?: NativeSaveTextFn,
): Promise<string | null> {
  return saveTextFile(
    `pomodorum-export-${new Date().toISOString().slice(0, 10)}.json`,
    buildSessionsJson(items),
    "application/json;charset=utf-8",
    "json",
    nativeSave,
  );
}
