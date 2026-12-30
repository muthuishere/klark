import { act, render, screen } from '@testing-library/react';
import { MemoryRouter } from 'react-router-dom';
import { AuthProvider } from '../auth';
import { AppRoutes } from '../App';
import { mockFetch, setBase } from './helpers';

class NoES { addEventListener() {} close() {} onopen = null; onerror = null; }
type Reply = { status?: number; body?: unknown };
let list: () => Reply | Promise<Reply>;
let tree: (id: string) => Reply | Promise<Reply>;
const mac = { id: 'mac', name: 'mac', online: true };
const agent = { pane_id: 'p1', agent: 'claude', agent_status: 'idle', label: 'fix the build', cwd: '/x/api' };

const mount = () => {
  mockFetch((u) => {
    const p = new URL(u, 'http://x').pathname.replace(/^\/klark/, '');
    if (p === '/api/auth/me') return { body: { username: 'alice', admin: true } };
    if (p === '/api/machines') return list();
    const m = /^\/api\/machines\/([^/]+)\/tree$/.exec(p);
    return m ? tree(m[1]) : { status: 404, body: {} };
  });
  render(<MemoryRouter initialEntries={['/']} future={{ v7_startTransition: true, v7_relativeSplatPath: true }}><AuthProvider><AppRoutes /></AuthProvider></MemoryRouter>);
};
const pass = (ms: number) => act(async () => { await vi.advanceTimersByTimeAsync(ms); });

describe('the agent list is never silently empty', () => {
  beforeEach(() => {
    vi.useFakeTimers();
    setBase('/klark/'); vi.stubGlobal('EventSource', NoES); sessionStorage.clear(); localStorage.clear();
    list = () => ({ body: [mac] });
    tree = () => ({ body: { panes: [agent] } });
  });
  afterEach(() => { vi.useRealTimers(); });

  it('keeps the agents when a machine stops answering, and says so', async () => {
    mount();
    await pass(50);
    expect(screen.getByText('fix the build')).toBeInTheDocument();
    tree = () => ({ status: 504, body: { error: 'timeout' } });
    await pass(4100);
    expect(screen.getByText('fix the build')).toBeInTheDocument();
    expect(screen.getByText(/mac is not answering/)).toBeInTheDocument();
    tree = () => ({ body: { panes: [agent] } });
    await pass(4100);
    expect(screen.queryByText(/mac is not answering/)).toBeNull();
  });

  it('keeps the agents and reports the hub when the hub goes away', async () => {
    mount();
    await pass(50);
    list = () => { throw new TypeError('down'); };
    await pass(4100);
    expect(screen.getByText('fix the build')).toBeInTheDocument();
    expect(screen.getByRole('alert')).toHaveTextContent(/did not answer|down/);
  });

  it('says the hub is not answering when nothing was ever loaded', async () => {
    list = () => { throw new TypeError('down'); };
    mount();
    await pass(50);
    expect(screen.getByRole('heading', { name: 'The hub is not answering' })).toBeInTheDocument();
    expect(screen.queryByText('Pick an agent')).toBeNull();
    list = () => ({ body: [mac] });
    await pass(4100);
    expect(screen.getByText('fix the build')).toBeInTheDocument();
  });

  it('shows a fast machine while a slow one is still loading', async () => {
    list = () => ({ body: [mac, { id: 'box', name: 'box', online: true }] });
    tree = (id) => (id === 'box' ? new Promise(() => {}) : { body: { panes: [agent] } });
    mount();
    await pass(50);
    expect(screen.getByText('fix the build')).toBeInTheDocument();
    expect(screen.getByText('Loading the agents on box…')).toBeInTheDocument();
  });

  it.each([
    [{ panes: [] }, 'No agents are running on mac.'],
    [{ panes: [{ pane_id: 's', cwd: '/x' }] }, /Turn on "Show all panes" to see its 1 other pane\./],
    [{ error: 'connect: refused' }, /No klark session is answering on mac/],
  ])('says why a linked machine has no agents', async (body, text) => {
    tree = () => ({ body });
    mount();
    await pass(50);
    expect(screen.getByText(text)).toBeInTheDocument();
    expect(screen.getByRole('heading', { name: 'No agents to show' })).toBeInTheDocument();
  });
});
