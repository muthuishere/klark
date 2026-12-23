import { createContext, useContext, type ReactNode } from 'react';

/** Which <details> are open, kept outside the rows so a row scrolled out of the window and back keeps its state. */
export const OpenCtx = createContext<{ has: (k: string) => boolean; set: (k: string, open: boolean) => void }>({ has: () => false, set: () => {} });
/** How a tool row links a file path (e.g. transport.fileUrl bound to the pane); without it the path is plain text. */
export const FileHrefCtx = createContext<((path: string, line?: number) => string) | null>(null);
/** The pane's folder: file paths under it are shown relative. */
export const CwdCtx = createContext<string | undefined>(undefined);

export function Details({ k, defaultOpen, className, children }: { k: string; defaultOpen?: boolean; className?: string; children: (open: boolean) => ReactNode }) {
  const o = useContext(OpenCtx);
  const open = o.has('x:' + k) ? o.has(k) : !!defaultOpen;
  return (
    <details className={className} open={open} onToggle={(e) => { const v = (e.currentTarget as HTMLDetailsElement).open; if (v !== open) { o.set('x:' + k, true); o.set(k, v); } }}>
      {children(open)}
    </details>
  );
}
