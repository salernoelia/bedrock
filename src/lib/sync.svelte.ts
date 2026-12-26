// Sync state shown in the sidebar footer and the sync log view.

export interface LogEntry {
  at: number;
  message: string;
  error: boolean;
}

export const sync = $state({
  state: "idle" as "idle" | "running" | "error" | "confirm" | "offline",
  message: "",
  log: [] as LogEntry[],
});
