import { forwardRef, useCallback, useImperativeHandle, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { atBottom, computeWindow, offsets } from '../windowing';

export interface VirtualHandle { scrollToIndex: (i: number) => void; scrollToBottom: () => void }
interface Props<T> {
  items: T[];
  getKey: (t: T) => string;
  render: (t: T, index: number) => ReactNode;
  estimate?: number;
  overscan?: number;
  className?: string;
  onPinnedChange?: (pinned: boolean) => void;
  /** Shown inside the column above the first row. */
  header?: ReactNode;
}

/**
 * Windowed chat list: only rows near the viewport are in the DOM; the rest are two spacers of the exact height
 * they would take (measured once a row has been drawn, estimated before). Stays pinned to the bottom while the
 * reader is there, so new rows follow; scrolling up unpins.
 */
function VirtualListInner<T>({ items, getKey, render, estimate = 90, overscan = 900, className = '', onPinnedChange, header }: Props<T>, ref: React.Ref<VirtualHandle>) {
  const sc = useRef<HTMLDivElement>(null);
  const heights = useRef(new Map<string, number>());
  const nodes = useRef(new Map<string, HTMLElement>());
  const [version, setVersion] = useState(0);
  const [scrollTop, setScrollTop] = useState(0);
  const [viewport, setViewport] = useState(() => (typeof window === 'undefined' ? 800 : window.innerHeight));
  const pinned = useRef(true);
  const ro = useRef<ResizeObserver | null>(null);
  // Scroll state kept out of React so a scroll event re-renders only when the drawn rows change.
  const top = useRef(0); // the scroller's position at the last scroll event
  const lastHeight = useRef(0); // its scrollHeight then (a drop means content shrank, not that the reader scrolled)
  const mine = useRef<number | null>(null); // where our own last scrollTop write went (its event is not the reader)
  const touching = useRef(false);
  const lastUserScroll = useRef(-Infinity); // never, until the reader scrolls (performance.now() starts near 0 on load)
  const catchUp = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);

  const offs = useMemo(
    () => offsets(items.length, heights.current, (i) => getKey(items[i]), estimate),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [items, version, estimate],
  );
  const total = offs[items.length];
  // While pinned, the window follows the bottom even before the scroll position has caught up.
  void scrollTop; // state only to trigger a render; the position itself is in `top`
  const effTop = pinned.current ? Math.max(0, total - viewport) : top.current;
  const w = computeWindow(offs, effTop, viewport, overscan);
  const live = useRef({ w, offs, total, viewport });
  live.current = { w, offs, total, viewport };

  // Our own write to the bottom (its scroll event must not read as the reader scrolling).
  const toBottom = (el: HTMLDivElement) => {
    if (Math.abs(el.scrollTop + el.clientHeight - el.scrollHeight) <= 1) return;
    el.scrollTop = el.scrollHeight;
    mine.current = el.scrollTop;
  };
  // A finger on the screen, or momentum still running: never write scrollTop then (it stops iOS momentum).
  const readerBusy = () => touching.current || performance.now() - lastUserScroll.current < 250;
  const scheduleCatchUp = () => {
    clearTimeout(catchUp.current);
    catchUp.current = setTimeout(() => { if (pinned.current) setVersion((n) => n + 1); }, 260);
  };

  const measure = useCallback(() => {
    let changed = false;
    let above = 0;
    const el = sc.current;
    const top = el?.scrollTop ?? 0;
    const o = offs;
    items.forEach((it, i) => {
      const n = nodes.current.get(getKey(it));
      if (!n) return;
      const h = n.offsetHeight;
      if (h <= 0) return;
      const k = getKey(it);
      const prev = heights.current.get(k) ?? estimate;
      if (Math.abs(prev - h) > 0.5) {
        heights.current.set(k, h);
        changed = true;
        if (o[i + 1] <= top) above += h - prev; // a row above the viewport changed: keep what the reader sees still
      } else if (!heights.current.has(k)) heights.current.set(k, h);
    });
    if (changed) {
      if (above && el && !pinned.current) el.scrollTop = top + above;
      setVersion((v) => v + 1);
    }
  }, [items, getKey, estimate, offs]);

  useLayoutEffect(() => {
    measure();
    // Follow the bottom while pinned, but only when it moved (content grew), and never under the reader's finger.
    if (pinned.current && sc.current && !readerBusy()) toBottom(sc.current);
  });

  useLayoutEffect(() => {
    const el = sc.current;
    if (!el) return;
    const size = () => setViewport(el.clientHeight || window.innerHeight);
    size();
    const down = () => { touching.current = true; };
    const up = () => { touching.current = false; scheduleCatchUp(); };
    el.addEventListener('touchstart', down, { passive: true });
    el.addEventListener('touchend', up, { passive: true });
    el.addEventListener('touchcancel', up, { passive: true });
    const off = () => {
      el.removeEventListener('touchstart', down);
      el.removeEventListener('touchend', up);
      el.removeEventListener('touchcancel', up);
      clearTimeout(catchUp.current);
    };
    if (typeof ResizeObserver === 'undefined') return off;
    const obs = new ResizeObserver(() => { size(); });
    obs.observe(el);
    ro.current = new ResizeObserver(() => measure());
    nodes.current.forEach((n) => ro.current?.observe(n));
    return () => { off(); obs.disconnect(); ro.current?.disconnect(); };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const onScroll = () => {
    const el = sc.current;
    if (!el) return;
    const t = el.scrollTop, h = el.scrollHeight, vh = el.clientHeight || viewport;
    const ours = mine.current !== null && Math.abs(t - mine.current) <= 2;
    mine.current = null;
    if (!ours) { lastUserScroll.current = performance.now(); scheduleCatchUp(); }
    let p = pinned.current;
    if (!ours && h >= lastHeight.current && t < top.current - 1) p = false; // the reader moved up: let go at once
    else if (t >= top.current - 1 && atBottom(t, vh, h, 24)) p = true; // reached the bottom going down
    top.current = t;
    lastHeight.current = h;
    if (p !== pinned.current) { pinned.current = p; onPinnedChange?.(p); }
    // Re-render only when the rows to draw change, not on every scroll event.
    const L = live.current;
    const nw = computeWindow(L.offs, p ? Math.max(0, L.total - L.viewport) : t, L.viewport, overscan);
    if (nw.start !== L.w.start || nw.end !== L.w.end) setScrollTop(t);
  };

  useImperativeHandle(ref, () => ({
    scrollToBottom() {
      pinned.current = true;
      onPinnedChange?.(true);
      lastUserScroll.current = -Infinity;
      if (sc.current) toBottom(sc.current);
      setVersion((v) => v + 1);
    },
    scrollToIndex(i: number) {
      pinned.current = false;
      onPinnedChange?.(false);
      const y = Math.max(0, (offs[i] ?? 0) - 60);
      top.current = y;
      if (sc.current) { sc.current.scrollTop = y; mine.current = sc.current.scrollTop; }
      setScrollTop(y);
    },
  }));

  return (
    <div className={'chat-scroll ' + className} ref={sc} onScroll={onScroll} data-testid="chat-scroll">
      <div className="chat-col">
        {header}
        <div className="chat-pad" style={{ height: w.padTop }} aria-hidden="true" />
        {items.slice(w.start, w.end).map((it, n) => {
          const k = getKey(it);
          return (
            <div
              className="vrow"
              key={k}
              data-key={k}
              ref={(el) => {
                const prev = nodes.current.get(k);
                if (prev && prev !== el) ro.current?.unobserve(prev);
                if (el) { nodes.current.set(k, el); ro.current?.observe(el); } else nodes.current.delete(k);
              }}
            >
              {render(it, w.start + n)}
            </div>
          );
        })}
        <div className="chat-pad" style={{ height: w.padBottom }} aria-hidden="true" />
      </div>
    </div>
  );
}

export const VirtualList = forwardRef(VirtualListInner) as <T>(p: Props<T> & { ref?: React.Ref<VirtualHandle> }) => ReturnType<typeof VirtualListInner>;
