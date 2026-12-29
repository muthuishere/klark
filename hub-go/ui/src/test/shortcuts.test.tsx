import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter } from 'react-router-dom';
import { AuthProvider } from '../auth';
import { AppRoutes } from '../App';
import { pollVisible } from '../hooks';
import { allAgents, nextBlocked, rankAgents } from '../lib/agents';
import { keyLabel, matchShortcut, SHORTCUTS, type ShortcutId } from '../lib/shortcuts';
import { chatFor, machines, trees } from '../../mock/fixtures';
import { mockFetch, setBase } from './helpers';

const press = (key: string, init: KeyboardEventInit = {}, target: Element = document.body) => {
  const e = new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, ...init });
  Object.defineProperty(e, 'target', { value: target });
  return e;
};
const el = (html: string) => { const d = document.createElement('div'); d.innerHTML = html; return d.querySelector('[data-t]') ?? d.firstElementChild!; };

describe('the shortcut registry', () => {
  it('has one meaning per key combination', () => {
    const all = SHORTCUTS.flatMap((s) => s.keys);
    expect(new Set(all).size).toBe(all.length);
  });
  it('matches every entry, with Cmd on macOS and Ctrl elsewhere', () => {
    const cases: Array<[KeyboardEvent, boolean, ShortcutId | null]> = [
      [press('k', { metaKey: true }), true, 'palette'],
      [press('k', { ctrlKey: true }), false, 'palette'],
      [press('K', { ctrlKey: true }), false, 'palette'], // Caps Lock
      [press('k', { ctrlKey: true }), true, null], // macOS text editing: kill to end of line
      [press('k', { metaKey: true }), false, null],
      [press('k', { ctrlKey: true, shiftKey: true }), false, null], // the browser's console
      [press('k', { ctrlKey: true, altKey: true }), false, null], // AltGr
      [press('ArrowDown', { altKey: true }), false, 'next'],
      [press('ArrowUp', { altKey: true }), true, 'prev'],
      [press('ArrowLeft', { altKey: true }), false, null], // back
      [press('j'), false, 'next'], [press('k'), false, 'prev'], [press('n'), false, 'needs'], [press('t'), false, 'view'],
      [press('/'), false, 'message'], [press('?', { shiftKey: true }), false, 'help'], [press('Escape'), false, 'escape'],
      [press('t', { ctrlKey: true }), false, null], [press('n', { metaKey: true }), true, null], [press('J', { shiftKey: true }), false, null],
    ];
    for (const [e, mac, want] of cases) expect([e.key, e.ctrlKey, e.metaKey, mac, matchShortcut(e, { mac })]).toEqual([e.key, e.ctrlKey, e.metaKey, mac, want]);
  });
  it('leaves typing alone, and the terminal everything', () => {
    for (const box of [el('<textarea></textarea>'), el('<input type="search">'), el('<div contenteditable="true"></div>')]) {
      expect(matchShortcut(press('j', {}, box), { mac: false })).toBeNull();
      expect(matchShortcut(press('ArrowDown', { altKey: true }, box), { mac: false })).toBeNull();
      expect(matchShortcut(press('k', { ctrlKey: true }, box), { mac: false })).toBe('palette');
      expect(matchShortcut(press('Escape', {}, box), { mac: false })).toBe('escape');
    }
    expect(matchShortcut(press('j', {}, el('<input type="checkbox">')), { mac: false })).toBe('next');
    const term = el('<div class="terminal-view"><textarea data-t></textarea></div>');
    for (const e of [press('j', {}, term), press('Escape', {}, term), press('k', { ctrlKey: true }, term)]) expect(matchShortcut(e, { mac: false })).toBeNull();
    const taken = press('Escape'); taken.preventDefault();
    expect(matchShortcut(taken)).toBeNull();
  });
  it('can switch the single keys off', () => {
    expect(matchShortcut(press('j'), { singleKeys: false, mac: false })).toBeNull();
    expect(matchShortcut(press('?'), { singleKeys: false, mac: false })).toBeNull();
    expect(matchShortcut(press('k', { ctrlKey: true }), { singleKeys: false, mac: false })).toBe('palette');
    expect(matchShortcut(press('Escape'), { singleKeys: false, mac: false })).toBe('escape');
  });
  it('names the modifier of the system', () => {
    expect(keyLabel('Mod+k', true)).toBe('⌘ K');
    expect(keyLabel('Mod+k', false)).toBe('Ctrl K');
    expect(keyLabel('Alt+ArrowUp', false)).toBe('Alt ↑');
  });
});

const items = machines.map((machine) => ({ machine, tree: trees[machine.id] as never }));

describe('agent order', () => {
  it('puts the blocked agent first and finds by folder or machine', () => {
    const rows = allAgents(items);
    expect(rankAgents(rows, '')[0].pane.agent_status).toBe('blocked');
    expect(rankAgents(rows, 'reqsume')[0].pane.cwd).toContain('reqsume');
    expect(rankAgents(rows, 'build-box').map((r) => r.machineId)).toContain('build-box');
    expect(rankAgents(rows, 'zzzzqqq')).toEqual([]);
  });
  it('finds the next agent that needs you, and none when it is the open one', () => {
    const rows = allAgents(items);
    const b = nextBlocked(rows)!;
    expect(b.pane.pane_id).toBe('p2');
    expect(nextBlocked(rows, { machine: 'build-box', pane: 'p1' })?.pane.pane_id).toBe('p2');
    expect(nextBlocked(rows, { machine: b.machineId, pane: b.pane.pane_id })).toBeUndefined();
  });
});

vi.mock('@xterm/xterm', () => ({ Terminal: class { unicode = { activeVersion: '' }; cols = 80; rows = 24; loadAddon() {} open() {} write() {} reset() {} resize() {} dispose() {} } }));
vi.mock('@xterm/addon-unicode11', () => ({ Unicode11Addon: class {} }));
vi.mock('@xterm/xterm/css/xterm.css', () => ({}));

class NoES { addEventListener() {} close() {} onopen = null; onerror = null; constructor(public url: string) {} }
const hub = () => mockFetch((u) => {
  const p = new URL(u, 'http://x').pathname;
  if (p === '/api/auth/me') return { body: { username: 'alice', displayName: 'Alice' } };
  if (p === '/api/machines') return { body: machines };
  let m = /^\/api\/machines\/([^/]+)\/tree$/.exec(p);
  if (m) return { body: trees[m[1]] };
  m = /^\/api\/machines\/([^/]+)\/panes\/([^/]+)\/chat$/.exec(p);
  return m ? { body: chatFor(m[1], m[2]) } : { status: 404, body: { error: 'nope' } };
});
const mount = (path: string) => render(<MemoryRouter initialEntries={[path]} future={{ v7_startTransition: true, v7_relativeSplatPath: true }}><AuthProvider><AppRoutes /></AuthProvider></MemoryRouter>);

describe('keys in the app', () => {
  beforeEach(() => { setBase('/'); vi.stubGlobal('EventSource', NoES); sessionStorage.clear(); localStorage.clear(); });

  it('jumps to an agent from the box, and gives focus back on Escape', async () => {
    hub();
    mount('/m/macbook/p/p1');
    const box = await screen.findByLabelText('Message');
    await screen.findByRole('link', { name: /sidebar polish/ });
    box.focus();
    fireEvent.keyDown(box, { key: 'k', ctrlKey: true });
    const find = screen.getByRole('combobox', { name: 'Jump to an agent' });
    expect(find).toHaveFocus();
    expect(screen.getAllByRole('option')[0]).toHaveTextContent('needs you');
    await userEvent.keyboard('{Escape}');
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(box).toHaveFocus();
    fireEvent.keyDown(box, { key: 'k', ctrlKey: true });
    await userEvent.type(screen.getByRole('combobox'), 'sidebar pol{Enter}');
    expect(await screen.findByRole('heading', { name: 'sidebar polish' })).toBeInTheDocument();
  });

  it('moves through the list, to the one that needs you, into the message box and out, and lists the keys', async () => {
    hub();
    mount('/m/macbook/p/p1');
    await screen.findByLabelText('Message');
    await screen.findByRole('link', { name: /sidebar polish/ });
    const open = () => document.querySelector('.side-list a.cur')?.getAttribute('data-pane');
    const first = open();
    await userEvent.keyboard('j');
    await waitFor(() => expect(open()).not.toBe(first));
    await userEvent.keyboard('k');
    await waitFor(() => expect(open()).toBe(first));
    await userEvent.keyboard('n');
    await waitFor(() => expect(open()).toBe('p2'));
    await userEvent.keyboard('n');
    expect(await screen.findByText('No other agent needs you.')).toBeInTheDocument();
    await userEvent.keyboard('/');
    const box = screen.getByLabelText('Message');
    expect(box).toHaveFocus();
    await userEvent.keyboard('j?');
    expect(box).toHaveValue('j?');
    await userEvent.keyboard('{Escape}');
    expect(box).not.toHaveFocus();
    await userEvent.keyboard('?');
    expect(screen.getByRole('dialog', { name: 'Keyboard shortcuts' })).toBeInTheDocument();
    await userEvent.keyboard('{Escape}');
    await userEvent.keyboard('t');
    await waitFor(() => expect(document.querySelector('.terminal-view')).toBeVisible());
  });
});

describe('pollVisible', () => {
  afterEach(() => { vi.useRealTimers(); Object.defineProperty(document, 'hidden', { configurable: true, value: false }); });
  it('asks nothing while the tab is hidden and catches up when shown', async () => {
    vi.useFakeTimers();
    const run = vi.fn();
    const hidden = (v: boolean) => { Object.defineProperty(document, 'hidden', { configurable: true, value: v }); document.dispatchEvent(new Event('visibilitychange')); };
    const stop = pollVisible(run, 1000);
    await vi.advanceTimersByTimeAsync(2000);
    expect(run).toHaveBeenCalledTimes(3);
    hidden(true);
    await vi.advanceTimersByTimeAsync(10000);
    expect(run).toHaveBeenCalledTimes(3);
    hidden(false);
    await vi.advanceTimersByTimeAsync(0);
    expect(run).toHaveBeenCalledTimes(4);
    stop();
  });
});
