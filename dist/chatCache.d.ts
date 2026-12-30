import type { Transport } from './transport';
import type { ChatItem, Offer } from './types';
/** The chats last looked at, in memory only, so going back to an agent shows it at once. Per Transport. */
export interface CachedChat {
    items: ChatItem[];
    offers: Offer[];
    source: string;
}
export declare const CHAT_CACHE_MAX = 20;
export declare const peekChat: (t: Transport, key: string) => CachedChat | undefined;
export declare function putChat(t: Transport, key: string, c: CachedChat): void;
/** Forget every cached chat (sign out: the next viewer of this tab may be someone else). */
export declare function clearChatCache(): void;
