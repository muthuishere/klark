/** Wire types of klark hub's chat API (hub-go/API.md "Chat rows", "Pane SSE"). */
export type ItemKind = 'text' | 'user' | 'tool_use' | 'tool_result' | 'thinking' | 'command' | 'output';
/** One transcript item, as the hub sends it. html is server-rendered (markdown/ANSI) and already escaped. */
export interface ChatItem {
    id: string;
    role?: string;
    kind: ItemKind | string;
    html?: string;
    text?: string;
    time?: string;
    tool?: string;
    summary?: string;
    input?: string;
    ok?: boolean;
    toolUseId?: string;
    lines?: number;
    /** Set by the composer on a message it has sent and the transcript does not show yet. */
    pending?: boolean | 'late';
    /** Structured view of a tool call, built by the hub from the call's input (all optional; an older hub sends none and the row is drawn plain). */
    op?: ToolOp | 'slash' | string;
    label?: string;
    command?: string;
    path?: string;
    lang?: string;
    diff?: Diff;
    todos?: Todo[];
    args?: Arg[];
    questions?: Question[];
    truncated?: boolean;
}
/** The canonical operation of a tool call, from the hub's per-agent tool table ("slash" marks a slash-command line of the user). */
export type ToolOp = 'run' | 'read' | 'edit' | 'write' | 'search' | 'fetch' | 'todo' | 'agent' | 'other';
/** Diff lines are prefixed: "+" added, "-" removed, " " context, "@" a hunk header or a "N unchanged lines" marker. */
export interface DiffFile {
    path: string;
    kind: 'created' | 'modified' | 'deleted' | 'moved' | string;
    from?: string;
    added: number;
    removed: number;
    lines?: string[];
    more?: number;
}
export interface Diff {
    files: DiffFile[];
    truncated?: boolean;
    more?: number;
}
export interface Todo {
    content: string;
    status: 'pending' | 'in_progress' | 'completed' | string;
}
export interface Arg {
    k: string;
    v: string;
}
/** A file the agent offered for download. */
export interface Offer {
    id: string;
    name: string;
    size?: number;
    mime?: string;
    url: string;
}
export interface Choice {
    key: string;
    label: string;
    checked?: boolean;
    writeIn?: boolean;
    recommended?: boolean;
    /** The exact keys that pick it, when arrows down or the digit do not. */
    keys?: string[];
}
/** A question the agent asked with its ask tool (on the tool_use row). */
export interface Question {
    question: string;
    header?: string;
    options: string[];
    multi?: boolean;
}
/** A question the agent waits on: a numbered menu (choices, selected = the highlighted key) or quick replies. */
export interface Blocked {
    question: string;
    options?: {
        label: string;
        send: string;
        enter: boolean;
    }[];
    choices?: Choice[];
    selected?: string;
    /** Question menus: "1/3", options toggle, the write-in field is open, footer actions, digits answer directly. */
    step?: string;
    multi?: boolean;
    writing?: boolean;
    nav?: ('back' | 'next' | 'skip' | 'submit' | string)[];
    direct?: boolean;
    /** The key that leaves a multi select, when it is not enter. */
    nextKey?: string;
}
/** GET .../chat and the `chat` SSE event (`replace` = the rows are the whole chat). */
export interface ChatPayload {
    rows: ChatItem[];
    replace?: boolean;
    rev?: string | number;
    agent?: string;
    status?: string;
    source?: string;
    error?: string;
    offers?: Offer[];
    blocked?: Blocked | null;
}
export interface MachineInfo {
    id: string;
    name: string;
    online: boolean;
    version?: string;
    protocol?: number;
    lastSeen?: string;
}
export interface Workspace {
    workspace_id: string;
    label?: string;
    number?: number;
    agent_status?: string;
    /** Hierarchy hints a machine adds (all optional: an older machine sends none and the sidebar groups by folder). */
    session?: string;
    branch?: string;
    ahead?: number;
    behind?: number;
    /** Id of the main checkout's workspace when this one is a linked git worktree of it. */
    worktree_of?: string;
    worktree?: {
        repo_key?: string;
        repo_name?: string;
        repo_root?: string;
        checkout_path?: string;
        is_linked_worktree?: boolean;
    };
}
export interface Tab {
    tab_id: string;
    workspace_id: string;
    label?: string;
    number?: number;
}
export interface PaneInfo {
    pane_id: string;
    workspace_id?: string;
    tab_id?: string;
    label?: string;
    title?: string;
    terminal_title_stripped?: string;
    agent?: string;
    display_agent?: string;
    agent_status?: string;
    cwd?: string;
    foreground_cwd?: string;
    focused?: boolean;
}
export interface Tree {
    workspaces?: Workspace[];
    tabs?: Tab[];
    panes?: PaneInfo[];
}
/** A machine and its session tree (what the sidebar lists). */
/** feed.list, read-only (ADR 0015): what a feed watches is never included. */
export interface FeedInfo {
    id: string;
    label: string;
    kind: string;
    agents: string[];
    state: string;
    running: boolean;
    last_delivery?: number | null;
}
export interface MachineTree {
    machine: MachineInfo;
    /** The last tree the machine sent; a host keeps it while `error` is set. */
    tree?: Tree;
    /** The first tree is still on its way. */
    loading?: boolean;
    /** Why the latest tree request failed. */
    error?: string;
}
