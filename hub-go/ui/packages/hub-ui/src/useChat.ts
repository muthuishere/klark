import { useCallback, useEffect, useRef, useState, type RefObject } from 'react';
import { mergeItems } from './chat';
import { peekChat, putChat } from './chatCache';
import { decodeBase64, type TerminalHandle } from './components/Terminal';
import type { SseState } from './sse';
import type { Transport } from './transport';
import type { Blocked, ChatItem, ChatPayload, Offer } from './types';

export interface ChatData {
  items: ChatItem[]; offers: Offer[]; loading: boolean; error: string | null; live: SseState;
  size: { cols: number; rows: number }; blocked: Blocked | null; reload: () => Promise<void>;
  /** Where the rows come from: the agent's log (`jsonl`), else its screen (`screen`); "" until known. */
  source?: string;
}

/** How long a cached chat waits for the stream before it is fetched too (a proxy may hold the stream back). */
const STREAM_WAIT_MS = 1500;

interface State { key: string; items: ChatItem[]; offers: Offer[]; source: string; loading: boolean; error: string | null; blocked: Blocked | null }

/**
 * One agent's chat: an initial getChat, then `chat` events (rows upserted by id; `replace` = the whole chat). A
 * reconnect refetches what was missed. With a `resumes` transport a chat seen before is shown from memory and only
 * the newer rows are fetched. With `frames`, terminal output goes to `term`.
 */
export function useChat(transport: Transport, machine: string, agent: string, frames = false, term?: RefObject<TerminalHandle | null>): ChatData {
  const key = machine + '\n' + agent;
  const initial = (): State => {
    const c = transport.resumes ? peekChat(transport, key) : undefined;
    // A cached choice menu is never restored: its buttons type into the pane, so only a live one is shown.
    return { key, items: c?.items ?? [], offers: c?.offers ?? [], source: c?.source ?? '', loading: !c, error: null, blocked: null };
  };
  const [held, setHeld] = useState<State>(initial);
  const state = held.key === key ? held : initial(); // never another agent's rows, not even for one frame
  const [live, setLive] = useState<SseState>('connecting');
  const shown = useRef<{ transport: Transport; key: string }>(); // the agent the stream was last opened for
  const [size, setSize] = useState({ cols: 120, rows: 40 });
  const current = useRef(key);
  current.current = key;
  const update = useCallback((f: (s: State) => Partial<State>) => setHeld((s) => {
    if (current.current !== key) return s; // a late answer for the agent just left
    const base = s.key === key ? s : { key, items: [], offers: [], source: '', loading: true, error: null, blocked: null };
    return { ...base, ...f(base) };
  }), [key]);

  useEffect(() => {
    if (transport.resumes && held.key === key && !held.loading && !held.error) putChat(transport, key, { items: held.items, offers: held.offers, source: held.source });
  }, [transport, held, key]);

  // `whole`: the answer replaces what is held (a cached chat that may be out of date), else it is upserted into it.
  const fetchChat = useCallback((whole: boolean) =>
    transport.getChat(machine, agent)
      .then((p: ChatPayload) => {
        // Cached here, not only after the render, so a stream opened next already resumes from these rows.
        if (transport.resumes && !peekChat(transport, key)) putChat(transport, key, { items: p.rows ?? [], offers: p.offers ?? [], source: p.source ?? '' });
        update((s) => ({
          blocked: p.blocked ?? null,
          items: s.items.length && !(whole && (p.rows?.length || p.source)) ? mergeItems(s.items, p.rows ?? []) : p.rows ?? [],
          offers: p.offers ?? [],
          source: p.source ?? '',
          error: null, loading: false,
        }));
      })
      .catch((e: Error) => update(() => ({ error: e.message, loading: false }))), [transport, machine, agent, key, update]);
  const load = useCallback(() => fetchChat(false), [fetchChat]);

  useEffect(() => {
    const cached = transport.resumes ? peekChat(transport, key) : undefined;
    // The same agent again (the terminal was toggled): only the stream is reopened; what is shown stays.
    const same = shown.current?.transport === transport && shown.current.key === key;
    shown.current = { transport, key };
    let dead = false;
    let close: (() => void) | undefined;
    let fallback: ReturnType<typeof setTimeout> | undefined;
    let first = true; // the first event of a connection says what the chat is now
    if (!same) setHeld(initial());
    const after = () => {
      const c = peekChat(transport, key);
      return c?.source === 'jsonl' ? c.items[c.items.length - 1]?.id : undefined;
    };
    const open = () => {
      if (dead) return;
      close = transport.events(machine, agent, transport.resumes ? { frames, after } : { frames }, {
        state: (s) => { if (s === 'connecting') first = true; setLive(s); },
        resync: () => { if (!transport.resumes) void load(); },
        chat: (p) => {
          clearTimeout(fallback);
          // A whole chat that was really read replaces the cached rows; anything else is upserted by id (a later
          // replace keeps rows the event lacks, the klark app's behaviour).
          const whole = transport.resumes === true && first && p.replace === true && (!!p.rows?.length || !!p.source);
          first = false;
          update((s) => ({
            blocked: p.blocked ?? null,
            // Screen rows and log rows never share ids: when the agent's log appears (or goes), its rows replace the others.
            items: whole || (p.replace && !!p.rows?.length && !!p.source && !!s.source && p.source !== s.source) ? p.rows ?? [] : mergeItems(s.items, p.rows ?? []),
            source: p.source ?? s.source,
            loading: false,
            error: p.error && !p.rows?.length && !s.items.length ? p.error : null,
          }));
        },
        frame: (f) => { const b = decodeBase64(f.data); if (f.reset) term?.current?.reset(b); else term?.current?.write(b); },
        size: (s) => { setSize(s); term?.current?.resize(s.cols, s.rows); },
        offer: (o) => update((s) => ({ offers: s.offers.some((x) => x.id === o.id) ? s.offers : [...s.offers, o] })),
      });
    };
    // The terminal cannot wait for the chat, and a transport that cannot resume has nothing to wait for.
    if (same) open();
    else if (!transport.resumes || (frames && !cached)) { void load(); open(); }
    else if (cached) { open(); fallback = setTimeout(() => void fetchChat(true), STREAM_WAIT_MS); }
    else void fetchChat(false).then(open);
    return () => { dead = true; clearTimeout(fallback); close?.(); };
    // `initial` and `held` are read once per agent.
  }, [transport, machine, agent, key, frames, load, fetchChat, term, update]);

  return { items: state.items, offers: state.offers, loading: state.loading, error: state.error, blocked: state.blocked, source: state.source, live, size, reload: load };
}
