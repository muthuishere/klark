import type { Transport } from './transport';
import type { ChatItem, Offer } from './types';

/** The chats last looked at, in memory only, so going back to an agent shows it at once. Per Transport. */
export interface CachedChat { items: ChatItem[]; offers: Offer[]; source: string }
export const CHAT_CACHE_MAX = 20;
let caches = new WeakMap<Transport, Map<string, CachedChat>>();

export const peekChat = (t: Transport, key: string) => caches.get(t)?.get(key);
export function putChat(t: Transport, key: string, c: CachedChat): void {
  let m = caches.get(t);
  if (!m) caches.set(t, (m = new Map()));
  m.delete(key);
  m.set(key, c);
  if (m.size > CHAT_CACHE_MAX) m.delete(m.keys().next().value!);
}
/** Forget every cached chat (sign out: the next viewer of this tab may be someone else). */
export function clearChatCache(): void { caches = new WeakMap(); }
