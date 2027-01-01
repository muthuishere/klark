import type { MachineTree, PaneInfo, Tree } from './types';
export declare const paneId: (p: PaneInfo) => string;
export declare const paneCwd: (p: PaneInfo) => string;
export declare const paneAgent: (p: PaneInfo) => string;
export declare const paneStatus: (p: PaneInfo) => string;
export declare const isAgent: (p: PaneInfo) => boolean;
export declare function agentKey(agent: string): 'claude' | 'devin' | 'codex' | 'opencode' | 'agy' | 'karya' | 'shell' | 'other';
export declare function agentIcon(agent: string): string;
export type AgentKind = ReturnType<typeof agentKey>;
/** The sidebar's filter chips, in this order. The glyphs of 'other' and 'shell' are their own: agentIcon wants an agent name. */
export declare const AGENT_KINDS: ReadonlyArray<{
    kind: AgentKind;
    label: string;
    icon: string;
}>;
/** A pane's filter kind. An agent that only reports a status has no name: it is 'other', not a shell. */
export declare function agentKind(p: PaneInfo): AgentKind;
/** The stored pick (one kind per line); unknown names are ignored. */
export declare function parseKinds(raw: string | null): Set<AgentKind>;
export declare function folderName(cwd?: string): string;
/** The pane's own name; else "agent · folder"; never a raw pane id when anything better exists. */
export declare function displayName(p: PaneInfo): string;
export declare function workspaceLabel(t: Tree | undefined, id?: string): string;
export declare const statusRank: (s: string) => 0 | 1 | 2 | 3;
/** `workspace` and `branch` are set for rows of a machine that sends the hierarchy fields (they are searched too). */
export interface Row {
    machineId: string;
    machineName: string;
    pane: PaneInfo;
    session: string;
    workspace?: string;
    branch?: string;
}
export interface Group {
    key: string;
    name: string;
    path: string;
    rows: Row[];
}
/** Every word (AND) must appear in the pane's name, agent, status, folder, full path, session or machine. */
export declare function matches(r: Row, words: string[]): boolean;
/** Match quality of one word in a text: exact 1000, prefix 800, word prefix 700, substring 500, fuzzy (in-order letters) 100-300; 0 = none. */
export declare function matchScore(text: string, word: string, fuzzy?: boolean): number;
/** Rank of a row for the search words (every word must match somewhere; the weakest word decides, the rest add a little). 0 = no match. */
export declare function rowScore(r: Row, words: string[]): number;
/** Pieces of text with the matched parts flagged, for <mark>. Every word is highlighted where it occurs as a substring. */
export declare function highlight(text: string, words: string[]): Array<{
    text: string;
    hit: boolean;
}>;
/** Recently touched agents: key "machine/pane" -> unix ms. Kept small in the Storage ("recent"). */
export declare const recentKey: (machine: string, pane: string) => string;
export declare const RECENT_MAX = 40;
export declare function parseRecent(raw: string | null): Record<string, number>;
export declare function touchRecent(prev: Record<string, number>, machine: string, pane: string, now?: number): Record<string, number>;
export declare const serializeRecent: (r: Record<string, number>) => string;
/**
 * Sidebar grouping: by project folder. With a search: best match first (groups ranked by their best row; a matching row always keeps its group).
 * Without: the machine's own order, unchanged (opening an agent never reorders it; recents live in their own section).
 * `kinds` keeps only those kinds of agent; empty or omitted keeps all.
 */
export declare function groupRows(rows: Row[], filter: string, showAll: boolean, kinds?: ReadonlySet<AgentKind>): Group[];
/** One workspace in the tree; `trees` are its linked git worktrees (only on a main checkout). */
export interface WsNode {
    id: string;
    label: string;
    branch?: string;
    ahead?: number;
    behind?: number;
    linked: boolean;
    rows: Row[];
    trees: WsNode[];
    count: number;
}
export interface SessionNode {
    key: string;
    name: string;
    workspaces: WsNode[];
    count: number;
}
export interface MachineNode {
    id: string;
    name: string;
    sessions: SessionNode[];
    count: number;
}
/** True when the machine sent the hierarchy fields (`session` or `worktree_of`); older machines do not and keep the folder grouping. */
export declare const hasHierarchy: (t?: Tree) => boolean;
/** A workspace label without the "<session> · " prefix a machine puts on other sessions' workspaces. */
export declare function plainWorkspaceLabel(label: string | undefined, session: string, number?: number): string;
/**
 * The machine > session > workspace > worktree > agent tree for machines that send the hierarchy fields.
 * A matching agent keeps every ancestor (workspace, its main repo, session, machine). Ordered like `groupRows`:
 * best match first, else the machine's natural order; a main checkout always stays above its own worktrees.
 */
export declare function buildHierarchy(items: MachineTree[], filter: string, showAll: boolean, kinds?: ReadonlySet<AgentKind>): {
    machines: MachineNode[];
    flat: Row[];
};
/** Why an online machine shows no agents, or that its list may be old; undefined when there is nothing to say. */
export declare function machineNote({ machine, tree, loading, error }: MachineTree, showAll?: boolean): string | undefined;
