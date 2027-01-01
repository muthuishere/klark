import type { ChatItem } from './types';
export interface ChatRowModel {
    key: string;
    kind: 'user' | 'text' | 'tools' | 'block' | 'ask';
    items: ChatItem[];
    stamp: string;
}
/** Fold the flat transcript into display rows (port of ChatRowModel.Build). */
export declare function buildRows(items: ChatItem[]): ChatRowModel[];
/** The answer to each question in an ask tool's result (undefined: not answered); null when the format is unknown. */
export declare function askAnswers(questions: string[], result: string): (string | undefined)[] | null;
/** Add or replace rows by id, keeping arrival order. New ids append. */
export declare function mergeItems(cur: ChatItem[], incoming: ChatItem[]): ChatItem[];
export interface ToolCall {
    key: string;
    kind: 'tool' | 'thinking';
    use?: ChatItem;
    result?: ChatItem;
}
/** Pair each tool_use with the result that follows it; thinking stands alone. */
export declare function pairCalls(items: ChatItem[]): ToolCall[];
export declare function verb(tool: string): [string, string];
/** The verb and noun of a tool call: from the hub's op when the row has one, else from the tool's name (older hubs). */
export declare function callVerb(c: ToolCall): [string, string];
export declare function opIcon(op?: string): string;
/** "Edited 3 files · Ran 11 commands · Updated todos · thought" for a run of calls, built from each call's op. */
export declare function groupPhrase(calls: ToolCall[]): string;
/** Total +added / -removed of the diffs in a run of calls. */
export declare function diffTotals(calls: ToolCall[]): {
    added: number;
    removed: number;
};
/** A path relative to the pane's folder when it is under it. */
export declare function relPath(p: string, cwd?: string): string;
export declare function toolIcon(tool: string): string;
/** "Read 3 files · Ran 2 commands · thought" */
export declare function phrase(tools: string[], thinking: number): string;
