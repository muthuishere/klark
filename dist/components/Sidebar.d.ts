import { type MouseEvent, type ReactNode } from 'react';
import { type Group, type Row } from '../panes';
import { type Storage } from '../storage';
import type { MachineTree } from '../types';
export interface SidebarProps {
    /** Machines and their trees (Transport.machines + tree). Offline machines are listed apart. */
    items: MachineTree[];
    loaded?: boolean;
    /** The open agent, marked current. */
    current?: {
        machine: string;
        pane: string;
    };
    /** The link of an agent (or of a machine, when pane is undefined); used as the anchor's href. */
    hrefFor?: (machine: string, pane?: string) => string;
    /** A plain left click on an entry (the default navigation is prevented when given). */
    onOpen?: (machine: string, pane: string | undefined, e: MouseEvent) => void;
    /** Controlled search text; omit to keep it inside. */
    filter?: string;
    onFilterChange?: (f: string) => void;
    /** Where folded groups (`folded`), the show-all toggle (`showall`) and the picked agent kinds (`kinds`) are remembered. Default localStorage. */
    store?: Storage;
    /** Extra content in a group's header (after its count). */
    renderGroupExtra?: (g: Group) => ReactNode;
    /** A row's second line. Default: "needs you · kind · machine · session". The "needs you" mark stays in front either way. */
    renderSubtitle?: (r: Row) => ReactNode;
    header?: ReactNode;
    /** Blocks under the header (lists, alerts), stacked full width: never in the header's one row. */
    belowHeader?: ReactNode;
    /** Right side of the footer (account menu, theme...). */
    footer?: ReactNode;
    /** Shown when there are no machines. */
    empty?: ReactNode;
    /** On top of the list, e.g. that the hub does not answer. Replaces the "Loading agents…" line. */
    notice?: ReactNode;
    /** Cmd/Ctrl+K focuses the search box. false: the host owns that key. Default true. */
    searchKey?: boolean;
}
/** Agents as a tree: project folder, then its agents with tree lines. Search (⌘K) ranks best match first and keeps the tree; with no search, the machine's own order (clicking never reorders); a small collapsible Recent section on top lists the last opened agents. Enter opens the top match, Esc clears. With two or more kinds of agent running, chips under the tabs filter both tabs by kind. */
export declare function Sidebar({ items, loaded, current, hrefFor, onOpen, filter: filterProp, onFilterChange, store, renderGroupExtra, renderSubtitle, header, belowHeader, footer, empty, notice, searchKey }: SidebarProps): import("react").JSX.Element;
