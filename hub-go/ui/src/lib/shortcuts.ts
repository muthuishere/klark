/** The one list of the hub's keys: the listener (components/Shortcuts) and the "?" help both read it. */
export type ShortcutId = 'palette' | 'next' | 'prev' | 'needs' | 'message' | 'view' | 'help' | 'escape';

export interface Shortcut {
  id: ShortcutId;
  label: string;
  /** Each entry is one way to press it: modifiers and a KeyboardEvent.key. `Mod` is Cmd on macOS, Ctrl elsewhere. */
  keys: string[];
}

export const SHORTCUTS: Shortcut[] = [
  { id: 'palette', label: 'Jump to an agent', keys: ['Mod+k'] },
  { id: 'next', label: 'Next agent in the list', keys: ['j', 'Alt+ArrowDown'] },
  { id: 'prev', label: 'Previous agent in the list', keys: ['k', 'Alt+ArrowUp'] },
  { id: 'needs', label: 'Next agent that needs you', keys: ['n'] },
  { id: 'message', label: 'Write a message', keys: ['/'] },
  { id: 'view', label: 'Switch between chat and terminal', keys: ['t'] },
  { id: 'help', label: 'Show keyboard shortcuts', keys: ['?'] },
  { id: 'escape', label: 'Leave the message box, close a panel', keys: ['Escape'] },
];

/** Keys handled by the box that has focus, listed in the help so there is one place to look. */
export const LOCAL_KEYS: Array<{ label: string; keys: string[] }> = [
  { label: 'Send the message', keys: ['Enter'] },
  { label: 'New line in the message', keys: ['Shift+Enter'] },
  { label: 'Pick a slash command', keys: ['ArrowUp', 'ArrowDown', 'Tab'] },
  { label: 'Next or previous match in chat search', keys: ['Enter', 'Shift+Enter'] },
  { label: 'Open the top match in the sidebar search', keys: ['Enter'] },
];

export const isMac = () => typeof navigator !== 'undefined' && /Mac|iP(hone|ad|od)/.test(navigator.platform || navigator.userAgent);

/** "Mod+k" -> "⌘ K" on macOS, "Ctrl K" elsewhere. */
export function keyLabel(combo: string, mac = isMac()): string {
  const names: Record<string, string> = { Mod: mac ? '⌘' : 'Ctrl', Alt: mac ? '⌥' : 'Alt', Shift: mac ? '⇧' : 'Shift', ArrowUp: '↑', ArrowDown: '↓', Escape: 'Esc' };
  return combo.split('+').map((p) => names[p] ?? (p.length === 1 && combo.includes('+') ? p.toUpperCase() : p)).join(' ');
}

type Press = Pick<KeyboardEvent, 'key' | 'metaKey' | 'ctrlKey' | 'altKey' | 'shiftKey'>;

function pressed(combo: string, e: Press, mac: boolean): boolean {
  const parts = combo.split('+');
  const key = parts.pop()!;
  const mod = parts.includes('Mod'), alt = parts.includes('Alt');
  if (e.metaKey !== (mod && mac) || e.ctrlKey !== (mod && !mac) || e.altKey !== alt) return false;
  // Shift is part of typing "?" and "/" on many layouts, so it only matters where a modifier is named.
  if ((mod || alt || key.length > 1) && e.shiftKey !== parts.includes('Shift')) return false;
  return key.length === 1 && (mod || alt) ? e.key.toLowerCase() === key : e.key === key;
}

export interface Where { mac?: boolean; singleKeys?: boolean }

const TYPING = 'textarea, select, [contenteditable]:not([contenteditable="false"]), input:not([type="checkbox"]):not([type="radio"]):not([type="button"]):not([type="submit"])';

/**
 * The shortcut a key press means here, or null. The live terminal keeps every key; a box being typed in keeps all but
 * Mod+K and Escape; bare letters can be switched off (WCAG 2.1.4).
 */
export function matchShortcut(e: KeyboardEvent, { mac = isMac(), singleKeys = true }: Where = {}): ShortcutId | null {
  if (e.defaultPrevented || e.isComposing) return null;
  const t = e.target instanceof Element ? e.target : null;
  if (t?.closest('.terminal-view')) return null;
  const typing = !!t?.closest(TYPING);
  for (const s of SHORTCUTS) {
    for (const combo of s.keys) {
      if (!pressed(combo, e, mac)) continue;
      if (typing && s.id !== 'palette' && s.id !== 'escape') return null;
      if (!singleKeys && combo.length === 1) return null;
      return s.id;
    }
  }
  return null;
}

const SINGLE = 'klark:singlekeys';
export const singleKeysOn = () => { try { return localStorage.getItem(SINGLE) !== 'off'; } catch { return true; } };
export const setSingleKeys = (on: boolean) => { try { if (on) localStorage.removeItem(SINGLE); else localStorage.setItem(SINGLE, 'off'); } catch { /* private mode */ } };

export const HELP_EVENT = 'klark:shortcut-help';
export const openShortcutHelp = () => { window.dispatchEvent(new Event(HELP_EVENT)); };
