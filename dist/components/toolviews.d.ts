import { type ReactNode } from 'react';
import { type ToolCall } from '../chat';
import type { Arg, Diff, Todo } from '../types';
/** A box capped in height with a "Show all" toggle (no scrollbar of its own, so it never fights the page's scroll). */
export declare function Capped({ id, max, children }: {
    id: string;
    max: number;
    children: ReactNode;
}): import("react").JSX.Element;
export declare function DiffView({ diff, id }: {
    diff: Diff;
    id: string;
}): import("react").JSX.Element;
export declare function TodoList({ todos }: {
    todos: Todo[];
}): import("react").JSX.Element;
export declare function KV({ args }: {
    args: Arg[];
}): import("react").JSX.Element;
/** A tool call the hub described (it has an op): icon, verb, argument, +N −M / 2/5, state; the body depends on the op. */
export declare function OpCall({ c }: {
    c: ToolCall;
}): import("react").JSX.Element;
