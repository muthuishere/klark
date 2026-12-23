import { fireEvent, render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter } from 'react-router-dom';
import { AuthProvider } from '../auth';
import { AppRoutes } from '../App';
import { chatFor, files, machines, trees } from '../../mock/fixtures';
import { mockFetch, setBase } from './helpers';

class NoES { addEventListener() {} close() {} onopen = null; onerror = null; constructor(public url: string) { void url; } }

const API = '/Users/me/code/klark/hub-go/API.md';

function hub() {
  return mockFetch((u) => {
    const p = new URL(u, 'http://x').pathname.replace(/^\/klark/, '');
    if (p === '/api/auth/me') return { body: { username: 'alice', displayName: 'Alice', admin: true } };
    if (p === '/api/machines') return { body: machines };
    let m = /^\/api\/machines\/([^/]+)\/tree$/.exec(p);
    if (m) return { body: trees[m[1]] };
    m = /^\/api\/machines\/([^/]+)\/panes\/([^/]+)\/chat$/.exec(p);
    if (m) return { body: chatFor(m[1], m[2]) };
    if (/\/(input|keys)$/.test(p)) return { status: 204 };
    if (/^\/api\/machines\/[^/]+\/feeds$/.test(p)) return { body: { feeds: [] } };
    if (/^\/api\/files\/[^/]+$/.test(p)) return { body: files[new URL(u, 'http://x').searchParams.get('path')!].meta };
    if (p.endsWith('/raw')) return { body: files[API].body };
    return { status: 404, body: { error: 'nope' } };
  });
}
const firstLink = async () => (await screen.findAllByRole('link', { name: API }))[0];
const mount = () => render(<MemoryRouter initialEntries={['/m/macbook/p/p1']} future={{ v7_startTransition: true, v7_relativeSplatPath: true }}><AuthProvider><AppRoutes /></AuthProvider></MemoryRouter>);

describe('the file preview panel beside the chat', () => {
  beforeEach(() => {
    setBase('/klark/'); vi.stubGlobal('EventSource', NoES); sessionStorage.clear(); localStorage.clear();
    HTMLElement.prototype.setPointerCapture = () => {};
  });

  it('opens on a plain click of a file link, keeps the chat, and closes on Escape', async () => {
    hub();
    mount();
    const link = await firstLink();
    expect(screen.queryByLabelText('File preview')).toBeNull();
    await userEvent.click(link);
    const panel = await screen.findByLabelText('File preview');
    expect(panel).toBeInTheDocument();
    expect(screen.getByText('Where this stands', { exact: false })).toBeInTheDocument(); // chat stays mounted
    expect(within(panel).getByRole('navigation', { name: 'Path' })).toHaveTextContent('API.md');
    await userEvent.keyboard('{Escape}');
    expect(screen.queryByLabelText('File preview')).toBeNull();
  });

  it('closes from the close button', async () => {
    hub();
    mount();
    await userEvent.click(await firstLink());
    await userEvent.click(await screen.findByRole('button', { name: 'Close preview' }));
    expect(screen.queryByLabelText('File preview')).toBeNull();
  });

  it('leaves Cmd-click and Ctrl-click to the browser', async () => {
    hub();
    mount();
    const link = await firstLink();
    fireEvent.click(link, { metaKey: true });
    fireEvent.click(link, { ctrlKey: true });
    expect(screen.queryByLabelText('File preview')).toBeNull();
  });

  it('starts at the stored width and stores a new one after a drag', async () => {
    hub();
    localStorage.setItem('klark:filepanel:w', '500');
    mount();
    await userEvent.click(await firstLink());
    const panel = await screen.findByLabelText('File preview');
    expect(panel.style.width).toBe('500px');
    const grip = screen.getByRole('separator', { name: 'Resize preview' });
    const ptr = (type: string, clientX = 0) => fireEvent(grip, new MouseEvent(type, { bubbles: true, clientX })); // jsdom has no PointerEvent
    ptr('pointerdown');
    ptr('pointermove', window.innerWidth - 400);
    ptr('pointerup');
    expect(localStorage.getItem('klark:filepanel:w')).toBe('400');
    expect(screen.getByLabelText('File preview').style.width).toBe('400px');
  });
});
