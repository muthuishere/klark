import { type ReactNode } from 'react';
/** Which <details> are open, kept outside the rows so a row scrolled out of the window and back keeps its state. */
export declare const OpenCtx: import("react").Context<{
    has: (k: string) => boolean;
    set: (k: string, open: boolean) => void;
}>;
/** How a tool row links a file path (e.g. transport.fileUrl bound to the pane); without it the path is plain text. */
export declare const FileHrefCtx: import("react").Context<((path: string, line?: number) => string) | null>;
/** The pane's folder: file paths under it are shown relative. */
export declare const CwdCtx: import("react").Context<string | undefined>;
export declare function Details({ k, defaultOpen, className, children }: {
    k: string;
    defaultOpen?: boolean;
    className?: string;
    children: (open: boolean) => ReactNode;
}): import("react").JSX.Element;
