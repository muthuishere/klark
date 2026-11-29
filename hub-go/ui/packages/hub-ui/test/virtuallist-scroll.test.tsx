import { act, fireEvent, render } from '@testing-library/react';
import { VirtualList } from '../src/components/VirtualList';

const items = Array.from({ length: 200 }, (_, i) => ({ id: 'r' + i }));
let writes: number[] = [];
let top = 0;

beforeEach(() => {
  vi.useFakeTimers();
  writes = [];
  top = 0;
  Object.defineProperty(HTMLElement.prototype, 'scrollTop', { configurable: true, get: () => top, set: (v: number) => { top = v; writes.push(v); } });
  Object.defineProperty(HTMLElement.prototype, 'scrollHeight', { configurable: true, get: () => 5000 });
  Object.defineProperty(HTMLElement.prototype, 'clientHeight', { configurable: true, get: () => 600 });
});
afterEach(() => {
  vi.useRealTimers();
  delete (HTMLElement.prototype as unknown as Record<string, unknown>).scrollTop;
  delete (HTMLElement.prototype as unknown as Record<string, unknown>).scrollHeight;
  delete (HTMLElement.prototype as unknown as Record<string, unknown>).clientHeight;
});

const mount = (extra: Partial<Parameters<typeof VirtualList>[0]> = {}) =>
  render(<VirtualList items={items} getKey={(r: { id: string }) => r.id} render={(r: { id: string }) => <p>{r.id}</p>} {...(extra as object)} />);
const scroller = (c: HTMLElement) => c.querySelector('.chat-scroll') as HTMLElement;
const colHidden = (c: HTMLElement) => (c.querySelector('.chat-col') as HTMLElement).style.opacity === '0';

describe('VirtualList initial scroll and interaction', () => {
  it('stays hidden until settled, then reveals at the bottom', () => {
    const { container } = mount();
    expect(colHidden(container)).toBe(true);
    expect(writes.at(-1)).toBe(5000);
    act(() => { vi.advanceTimersByTime(400); });
    expect(colHidden(container)).toBe(false);
    expect(scroller(container).dataset.ready).toBe('true');
  });

  it('does not rewrite scrollTop when already at the bottom', () => {
    top = 4400; // scrollHeight - clientHeight
    mount();
    expect(writes).toEqual([]);
  });

  it('writes no scrollTop while the user is touching, and catches up after', () => {
    const onPinned = vi.fn();
    const { container, rerender } = mount({ onPinnedChange: onPinned });
    act(() => { vi.advanceTimersByTime(400); });
    top = 4400; writes = [];
    const sc = scroller(container);
    fireEvent.touchStart(sc, { touches: [{ clientY: 300 }] });
    top = 4000; // content grew / user moved a bit; we are away from the bottom but still pinned
    const more = [...items, { id: 'new1' }];
    rerender(<VirtualList items={more} getKey={(r: { id: string }) => r.id} render={(r: { id: string }) => <p>{r.id}</p>} onPinnedChange={onPinned} />);
    expect(writes).toEqual([]);
    fireEvent.touchEnd(sc);
    act(() => { vi.advanceTimersByTime(400); });
    expect(writes.at(-1)).toBe(5000);
  });

  it('unpins at once on an upward user scroll, even within 80px of the bottom', () => {
    const onPinned = vi.fn();
    const { container } = mount({ onPinnedChange: onPinned });
    act(() => { vi.advanceTimersByTime(400); });
    const sc = scroller(container);
    top = 4400; fireEvent.scroll(sc); // programmatic-style event at the bottom: no unpin
    expect(onPinned).not.toHaveBeenCalled();
    fireEvent.wheel(sc, { deltaY: 10 });
    top = 4410; fireEvent.scroll(sc); // downward
    expect(onPinned).not.toHaveBeenCalled();
    fireEvent.wheel(sc, { deltaY: -10 });
    expect(onPinned).toHaveBeenCalledWith(false);
  });

  it('unpins when the finger drags down (reading upward)', () => {
    const onPinned = vi.fn();
    const { container } = mount({ onPinnedChange: onPinned });
    const sc = scroller(container);
    fireEvent.touchStart(sc, { touches: [{ clientY: 300 }] });
    fireEvent.touchMove(sc, { touches: [{ clientY: 340 }] });
    expect(onPinned).toHaveBeenCalledWith(false);
  });

  it('a scroll event with negative delta during a gesture unpins', () => {
    const onPinned = vi.fn();
    const { container } = mount({ onPinnedChange: onPinned });
    act(() => { vi.advanceTimersByTime(400); });
    const sc = scroller(container);
    top = 4400; fireEvent.scroll(sc);
    fireEvent.touchStart(sc, { touches: [{ clientY: 300 }] });
    top = 4370; fireEvent.scroll(sc);
    expect(onPinned).toHaveBeenCalledWith(false);
  });

  it('does not re-render rows while scrolling inside the drawn window, and does when the window moves', () => {
    const renders = vi.fn();
    const r = (x: { id: string }) => { renders(x.id); return <p>{x.id}</p>; };
    const { container } = render(<VirtualList items={items} getKey={(x: { id: string }) => x.id} render={r} />);
    act(() => { vi.advanceTimersByTime(400); });
    const sc = scroller(container);
    top = 4400; fireEvent.scroll(sc);
    fireEvent.wheel(sc, { deltaY: -10 });
    top = 4300; fireEvent.scroll(sc); // unpinned, scrolling up a little
    act(() => { vi.advanceTimersByTime(100); });
    top = 4299; fireEvent.scroll(sc);
    act(() => { vi.advanceTimersByTime(100); });
    renders.mockClear();
    for (let y = 4299; y > 4290; y--) { top = y; fireEvent.scroll(sc); act(() => { vi.advanceTimersByTime(16); }); }
    expect(renders).not.toHaveBeenCalled();
    top = 1000; fireEvent.scroll(sc); // far outside the window
    act(() => { vi.advanceTimersByTime(100); });
    expect(renders).toHaveBeenCalled();
  });
});
