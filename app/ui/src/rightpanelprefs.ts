// Open state and width of the right panel (docs/specs/right-panel.md). Part of the startup code: the column is
// reserved before the first document, while the panel itself is loaded later.

export const RIGHT_DEFAULT_WIDTH = 290;
export const RIGHT_MIN_WIDTH = 180;
export const RIGHT_MAX_WIDTH = 600;
/** The workspace is not made narrower than this while the window allows it. */
export const WORKSPACE_MIN_WIDTH = 300;
export const RIBBON_WIDTH = 40;

export const OPEN_KEY = "rocksy.rightPanel";
export const WIDTH_KEY = "rocksy.rightPanelWidth";

export type Read = (key: string) => string | null;

/** Unavailable storage reads as nothing stored. */
export const readStorage: Read = (key) => {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
};

export function writeStorage(key: string, value: string): void {
  try {
    localStorage.setItem(key, value);
  } catch {
    /* storage unavailable */
  }
}

/** Closed unless "1" is stored. */
export function storedOpen(read: Read = readStorage): boolean {
  return read(OPEN_KEY) === "1";
}

export function clampWidth(width: number): number {
  return Math.min(RIGHT_MAX_WIDTH, Math.max(RIGHT_MIN_WIDTH, Math.round(width)));
}

/** The preferred width: the default when nothing valid is stored. */
export function storedWidth(read: Read = readStorage): number {
  const raw = read(WIDTH_KEY);
  const n = raw === null || raw.trim() === "" ? NaN : Number(raw);
  return Number.isFinite(n) ? clampWidth(n) : RIGHT_DEFAULT_WIDTH;
}

/**
 * Width shown: the preferred one, reduced so that the workspace keeps `WORKSPACE_MIN_WIDTH`, but never under the
 * minimum of the panel (a window too narrow for both keeps a usable panel).
 */
export function shownWidth(preferred: number, windowWidth: number, sidebarWidth: number): number {
  const room = windowWidth - RIBBON_WIDTH - sidebarWidth - WORKSPACE_MIN_WIDTH;
  return Math.max(RIGHT_MIN_WIDTH, Math.min(clampWidth(preferred), room));
}
