import { type ChatRowModel } from '../chat';
import { CwdCtx, FileHrefCtx, OpenCtx } from './ctx';
export { CwdCtx, FileHrefCtx, OpenCtx };
declare function ChatRowImpl({ row }: {
    row: ChatRowModel;
}): import("react").JSX.Element;
export declare function stripTags(html?: string): string;
/** A row re-renders only when its content (stamp) changes. */
export declare const ChatRow: import("react").MemoExoticComponent<typeof ChatRowImpl>;
