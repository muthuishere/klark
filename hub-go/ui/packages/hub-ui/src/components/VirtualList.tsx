import { forwardRef, useCallback, useEffect, useImperativeHandle, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from 'react';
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

const IDLE_MS = 150; // quiet time after the last touch/wheel/scroll event before the list may move itself again
const SETTLE_CAP_MS = 300;
const NATIVE_ANCHOR = typeof CSS !== 'undefined' && typeof CSS.supports === 'function' && CSS.supports('overflow-anchor', 'auto');

/**
 * Windowed chat list: only rows near the viewport are in the DOM; the rest are two spacers of the exact height
 * they would take (measured once a row has been drawn, estimated before). Stays pinned to the bottom while the
 * reader is there, so new rows follow; scrolling up unpins.
 */
function VirtualListInner<T>({ items, getKey, render, estimate = 90, overscan = 900, className = '', onPinnedChange, header }: Props<T>, ref: React.Ref<VirtualHandle>) {
  const sc = useRef<HTMLDivElement>(null);
  const heights = useRef(new Map<string, number>());
  const nodes = useRef(new Map<string, HTMLElement>());
  // First paint stays hidden (still laid out, so rows can be measured) until the bottom has settled.
  const [ready, setReady] = useState(false);
  const [version, setVersion] = useState(0);
  const [scrollTop, setScrollTop] = useState(0);
  const [viewport, setViewport] = useState(() => (typeof window === 'undefined' ? 800 : window.innerHeight));
  const pinned = useRef(true);
  const ro = useRef<ResizeObserver | null>(null);
  const touching = useRef(false);
  const lastActivity = useRef(0);
  const lastTop = useRef(0);
  const touchY = useRef(0);
  const idleTimer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const hasItems = items.length > 0;

  const offs = useMemo(
    () => offsets(items.length, heights.current, (i) => getKey(items[i]), estimate),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [items, version, estimate],
  );
  const total = offs[items.length];
  // While pinned, the window follows the bottom even before the scroll position has caught up.
  const effTop = pinned.current ? Math.max(0, total - viewport) : scrollTop;
  // First paint draws little beyond the screen; the full overscan comes once revealed.
  const ov = ready ? overscan : Math.min(overscan, 200);
  const w = computeWindow(offs, effTop, viewport, ov);
  const live = useRef({ offs, viewport, ov, w });
  live.current = { offs, viewport, ov, w };
  const scrollRaf = useRef(0);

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
      // Chrome/Firefox keep the reader's place natively (overflow-anchor); only Safari needs the manual correction.
      if (above && el && !pinned.current && !NATIVE_ANCHOR) el.scrollTop = top + above;
      setVersion((v) => v + 1);
    }
  }, [items, getKey, estimate, offs]);

  /** True while a finger, wheel or the momentum after them is moving the list: never write scrollTop then. */
  const interacting = () => touching.current || Date.now() - lastActivity.current < IDLE_MS;

  /** Move to the bottom, only when we are not already there and the reader is not driving. */
  const stick = (force = false) => {
    const el = sc.current;
    if (!el || (!force && interacting())) return;
    const target = el.scrollHeight - (el.clientHeight || 0);
    if (Math.abs(el.scrollTop - target) > 1) el.scrollTop = el.scrollHeight;
    lastTop.current = el.scrollTop;
  };

  // The viewport is the element's own height from the first layout (window.innerHeight includes phone browser chrome).
  useLayoutEffect(() => {
    const el = sc.current;
    if (!el) return;
    const size = () => setViewport(el.clientHeight || window.innerHeight);
    size();
    if (typeof ResizeObserver === 'undefined') return;
    const obs = new ResizeObserver(() => { size(); });
    obs.observe(el);
    ro.current = new ResizeObserver(() => measure());
    nodes.current.forEach((n) => ro.current?.observe(n));
    return () => { obs.disconnect(); ro.current?.disconnect(); };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useLayoutEffect(() => {
    measure();
    if (pinned.current) stick();
  });

  // Reveal one frame after the rows near the bottom are measured and scrolled to (300 ms cap as a fallback).
  useEffect(() => {
    if (ready) return;
    const cap = setTimeout(() => setReady(true), SETTLE_CAP_MS);
    return () => clearTimeout(cap);
  }, [ready, hasItems]);
  useEffect(() => {
    if (ready || !hasItems) return;
    const f1 = requestAnimationFrame(() => setReady(true));
    return () => cancelAnimationFrame(f1);
  }, [ready, hasItems, version]);

  const bump = () => {
    lastActivity.current = Date.now();
    clearTimeout(idleTimer.current);
    // When the gesture and its momentum are over, catch up with anything that arrived meanwhile.
    idleTimer.current = setTimeout(() => { if (pinned.current) stick(); }, IDLE_MS + 20);
  };
  useEffect(() => () => { clearTimeout(idleTimer.current); cancelAnimationFrame(scrollRaf.current); }, []);
  const unpin = () => {
    if (!pinned.current) return;
    pinned.current = false;
    if (sc.current) setScrollTop(sc.current.scrollTop); // the window was following the bottom, not scrollTop
    onPinnedChange?.(false);
  };
  const onTouchStart = (e: React.TouchEvent) => { touching.current = true; touchY.current = e.touches[0]?.clientY ?? 0; bump(); };
  const onTouchMove = (e: React.TouchEvent) => {
    const y = e.touches[0]?.clientY ?? 0;
    if (y - touchY.current > 2) unpin(); // finger moving down = reading upward
    touchY.current = y;
    bump();
  };
  const onTouchEnd = () => { touching.current = false; bump(); };
  const onWheel = (e: React.WheelEvent) => { if (e.deltaY < 0) unpin(); bump(); };

  const onScroll = () => {
    const el = sc.current;
    if (!el) return;
    const delta = el.scrollTop - lastTop.current;
    lastTop.current = el.scrollTop;
    const user = interacting();
    if (user) bump(); // scroll events of a gesture and its momentum extend it; programmatic ones never start one
    if (user && delta < -1) unpin();
    const p = !(user && delta < -1) && atBottom(el.scrollTop, el.clientHeight || viewport, el.scrollHeight);
    if (p !== pinned.current) {
      pinned.current = p;
      if (!p) setScrollTop(el.scrollTop);
      onPinnedChange?.(p);
    }
    // Re-render only when this scroll position would draw a different set of rows, at most once per frame.
    if (!pinned.current && !scrollRaf.current) {
      scrollRaf.current = requestAnimationFrame(() => {
        scrollRaf.current = 0;
        const e = sc.current;
        if (!e || pinned.current) return;
        const c = live.current;
        const n = computeWindow(c.offs, e.scrollTop, c.viewport, c.ov);
        if (n.start !== c.w.start || n.end !== c.w.end) setScrollTop(e.scrollTop);
      });
    }
  };

  useImperativeHandle(ref, () => ({
    scrollToBottom() {
      pinned.current = true;
      onPinnedChange?.(true);
      touching.current = false;
      lastActivity.current = 0;
      stick(true);
      setVersion((v) => v + 1);
    },
    scrollToIndex(i: number) {
      pinned.current = false;
      onPinnedChange?.(false);
      const y = Math.max(0, (offs[i] ?? 0) - 60);
      if (sc.current) { sc.current.scrollTop = y; lastTop.current = y; }
      setScrollTop(y);
    },
  }));

  return (
    <div className={'chat-scroll ' + className} ref={sc} onScroll={onScroll} onTouchStart={onTouchStart} onTouchMove={onTouchMove} onTouchEnd={onTouchEnd} onTouchCancel={onTouchEnd} onWheel={onWheel} data-testid="chat-scroll" data-ready={ready ? 'true' : 'false'}>
      <div className="chat-col" style={ready ? undefined : { opacity: 0 }}>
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
