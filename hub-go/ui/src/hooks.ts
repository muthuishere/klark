import { useCallback, useEffect, useState } from 'react';
import { api } from './lib/api';
import type { MachineTree } from '@muthuishere/klark-hub-ui';
import { transport } from './lib/transport';

/** Run `run` now and every `every` ms while the tab is visible; a hidden tab asks nothing and catches up when shown. */
export function pollVisible(run: () => unknown, every: number): () => void {
  let busy = false;
  const tick = async () => {
    if (busy) return; // a slow link must not stack requests
    busy = true;
    try { await run(); } finally { busy = false; }
  };
  void tick();
  const t = every > 0 ? setInterval(() => { if (!document.hidden) void tick(); }, every) : undefined;
  const shown = () => { if (!document.hidden && every > 0) void tick(); };
  document.addEventListener('visibilitychange', shown);
  return () => { clearInterval(t); document.removeEventListener('visibilitychange', shown); };
}

/** Poll a JSON endpoint; keeps the last good value while a refresh is in flight or failing. */
export function usePoll<T>(path: string | null, every = 5000): { data: T | undefined; error: string | null; reload: () => void } {
  const [data, setData] = useState<T>();
  const [error, setError] = useState<string | null>(null);
  const [n, setN] = useState(0);
  useEffect(() => {
    if (!path) return;
    let live = true;
    const run = () =>
      api<T>(path)
        .then((d) => { if (live) { setData(d); setError(null); } })
        .catch((e) => { if (live) setError(e.message); });
    const stop = pollVisible(run, every);
    return () => { live = false; stop(); };
  }, [path, every, n]);
  return { data, error, reload: useCallback(() => setN((x) => x + 1), []) };
}

export type { MachineTree };

/** Machines and their session trees, for the sidebar and the home page. */
export function useMachineTrees(every = 4000): { items: MachineTree[]; loaded: boolean; error: string | null } {
  const [items, setItems] = useState<MachineTree[]>([]);
  const [loaded, setLoaded] = useState(false);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    let last = '';
    const held = new Map<string, MachineTree['tree']>(); // the last tree of each machine: a failed request never empties the list
    // Nothing moved: keep the old objects, so the sidebar and the open page do not render again every few seconds.
    const show = (out: MachineTree[]) => {
      const now = JSON.stringify(out.map((i) => [{ ...i.machine, lastSeen: i.machine.online ? '' : i.machine.lastSeen }, i.tree, i.loading, i.error]));
      if (!live) return;
      if (now !== last) { last = now; setItems(out); }
      setLoaded(true);
      setError(null);
    };
    const run = async () => {
      try {
        const ms = await transport.machines();
        const out: MachineTree[] = ms.map((machine) => (machine.online ? { machine, tree: held.get(machine.id), loading: !held.has(machine.id) } : { machine }));
        await Promise.all(ms.map(async (machine, n) => {
          if (!machine.online) return;
          try {
            const tree = await transport.tree(machine.id);
            held.set(machine.id, tree);
            out[n] = { machine, tree };
          } catch (e) { out[n] = { machine, tree: held.get(machine.id), error: (e as Error).message }; }
          if (out.some((i) => i.loading)) show([...out]); // a slow machine does not hold back the others
        }));
        show(out);
      } catch (e) { if (live) setError((e as Error).message); }
    };
    const stop = pollVisible(run, every);
    return () => { live = false; stop(); };
  }, [every]);
  return { items, loaded, error };
}
