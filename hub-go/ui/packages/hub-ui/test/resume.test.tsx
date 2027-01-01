import { act, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { HubPane } from '../src/components/HubPane';
import { useChat } from '../src/useChat';
import { clearChatCache } from '../src/chatCache';
import { httpTransport, type EventHandlers, type Transport } from '../src/transport';
import type { ChatItem, PaneInfo } from '../src/types';

const row = (id: string, text: string, role = 'assistant'): ChatItem => ({ id, role, kind: role === 'user' ? 'user' : 'text', text });
const info = (pane_id: string) => ({ pane_id, agent: 'claude', agent_status: 'idle' }) as unknown as PaneInfo;

function fake() {
  const log = { chat: [] as string[], after: [] as Array<string | undefined>, typed: [] as string[] };
  const streams: Record<string, EventHandlers> = {};
  let fail = false;
  const t: Transport = {
    resumes: true,
    machines: async () => [], tree: async () => ({}),
    getChat: async (_m, a) => { log.chat.push(a); return { rows: [row(a + '1', 'history of ' + a)], source: 'jsonl' }; },
    events: (_m, a, o, h) => { log.after.push(o.after?.()); streams[a] = h; return () => {}; },
    send: async () => {},
    input: async (_m, _a, text) => { if (fail) throw new Error('offline'); log.typed.push(text); },
    keys: async (_m, _a, k) => { log.typed.push(k.join('+')); },
    upload: async () => ({ path: '' }), fileUrl: (_m, _a, p) => p,
  };
  return { t, log, streams, failInput: () => { fail = true; } };
}
const pane = (t: Transport, p: string) => <HubPane transport={t} machine="mac" pane={p} info={info(p)} online view="chat" onViewChange={() => {}} />;

describe('a chat seen before', () => {
  beforeEach(() => { clearChatCache(); sessionStorage.clear(); });

  it('shows at once on the way back and asks only for what is newer', async () => {
    const { t, log, streams } = fake();
    const v = render(pane(t, 'a'));
    await screen.findByText('history of a');
    await waitFor(() => expect(log.after).toEqual(['a1']));
    v.rerender(pane(t, 'b'));
    expect(screen.queryByText('history of a')).toBeNull();
    await screen.findByText('history of b');
    v.rerender(pane(t, 'a'));
    expect(screen.getByText('history of a')).toBeInTheDocument(); // no waiting
    expect(log.chat).toEqual(['a', 'b']); // no second fetch
    expect(log.after.at(-1)).toBe('a1');
    streams.a.chat?.({ rows: [row('a2', 'newer')], source: 'jsonl' });
    expect(await screen.findByText('newer')).toBeInTheDocument();
    expect(screen.getByText('history of a')).toBeInTheDocument();
  });

  it('is replaced when the hub answers with the whole chat', async () => {
    const { t, streams } = fake();
    const v = render(pane(t, 'a'));
    await screen.findByText('history of a');
    v.rerender(pane(t, 'b'));
    v.rerender(pane(t, 'a'));
    streams.a.state?.('connecting');
    streams.a.chat?.({ rows: [row('z1', 'another agent now')], source: 'jsonl', replace: true });
    expect(await screen.findByText('another agent now')).toBeInTheDocument();
    expect(screen.queryByText('history of a')).toBeNull();
  });
});

describe('a chat first read off the screen', () => {
  beforeEach(() => { clearChatCache(); sessionStorage.clear(); });
  it('drops the screen rows when the log appears, and then grows by id', async () => {
    const { t, streams } = fake();
    t.getChat = async () => ({ rows: [row('s0', 'read off the screen')], source: 'screen' });
    render(pane(t, 'a'));
    await screen.findByText('read off the screen');
    await waitFor(() => expect(streams.a).toBeDefined());
    act(() => streams.a.chat?.({ rows: [row('s0', 'read off the screen')], source: 'screen', replace: true }));
    act(() => streams.a.chat?.({ rows: [row('l1', 'from the log')], source: 'jsonl', replace: true }));
    expect(await screen.findByText('from the log')).toBeInTheDocument();
    expect(screen.queryByText('read off the screen')).toBeNull();
    act(() => streams.a.chat?.({ rows: [row('l2', 'newer')], source: 'jsonl' }));
    expect(await screen.findByText('newer')).toBeInTheDocument();
    expect(screen.getByText('from the log')).toBeInTheDocument();
  });
});

describe('the chat and terminal toggle', () => {
  beforeEach(() => { clearChatCache(); sessionStorage.clear(); });
  it.each([true, false])('keeps the chat shown and does not fetch it again (resumes: %s)', async (resumes) => {
    const { t, log, streams } = fake();
    t.resumes = resumes;
    const Probe = ({ frames }: { frames: boolean }) => { const c = useChat(t, 'mac', 'a', frames); return <div>{c.items.map((i) => i.text).join()}|{c.blocked?.question}</div>; };
    const v = render(<Probe frames={false} />);
    await screen.findByText(/history of a/);
    await waitFor(() => expect(streams.a).toBeDefined());
    act(() => streams.a.chat?.({ rows: [], source: 'jsonl', blocked: { question: 'allow?' } }));
    v.rerender(<Probe frames />);
    expect(screen.getByText('history of a|allow?')).toBeInTheDocument();
    expect(log.chat).toEqual(['a']);
    expect(log.after).toHaveLength(2);
  });
});

describe('sending', () => {
  beforeEach(() => { clearChatCache(); sessionStorage.clear(); });

  it('shows the message at once and hands over to the transcript row', async () => {
    const { t, log, streams } = fake();
    render(pane(t, 'a'));
    await screen.findByText('history of a');
    await waitFor(() => expect(streams.a).toBeDefined());
    await userEvent.type(screen.getByRole('textbox'), 'ship it{enter}');
    expect(screen.getByText('sending…')).toBeInTheDocument();
    expect(screen.getAllByText('ship it')).toHaveLength(1);
    expect(log.typed).toEqual(['ship it', 'enter']);
    streams.a.chat?.({ rows: [row('a9', 'ship it', 'user')], source: 'jsonl' });
    await waitFor(() => expect(screen.queryByText('sending…')).toBeNull());
    expect(screen.getAllByText('ship it')).toHaveLength(1);
  });

  it('keeps a message a busy agent has not logged yet, and says so', async () => {
    const { t, streams } = fake();
    render(pane(t, 'a'));
    await screen.findByText('history of a');
    await waitFor(() => expect(streams.a).toBeDefined());
    vi.useFakeTimers({ shouldAdvanceTime: true });
    const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
    await user.type(screen.getByRole('textbox'), 'later{enter}');
    await act(() => vi.advanceTimersByTimeAsync(31000));
    expect(screen.getByText('sent, not in the chat yet')).toBeInTheDocument();
    expect(screen.getByText('later')).toBeInTheDocument();
    act(() => streams.a.chat?.({ rows: [row('a9', 'later', 'user')], source: 'jsonl' }));
    vi.useRealTimers();
    await waitFor(() => expect(screen.queryByText('sent, not in the chat yet')).toBeNull());
    expect(screen.getAllByText('later')).toHaveLength(1);
  });

  it('adds no bubble of its own to a chat read off the screen', async () => {
    const { t, log } = fake();
    t.getChat = async () => ({ rows: [row('s1', 'on screen')], source: 'screen' });
    render(pane(t, 'a'));
    await screen.findByText('on screen');
    await userEvent.type(screen.getByRole('textbox'), 'hi{enter}');
    await waitFor(() => expect(log.typed).toEqual(['hi', 'enter']));
    expect(screen.queryByText('sending…')).toBeNull();
  });

  it('takes the message back, and presses nothing, when it did not arrive', async () => {
    const { t, log, failInput } = fake();
    render(pane(t, 'a'));
    await screen.findByText('history of a');
    failInput();
    await userEvent.type(screen.getByRole('textbox'), 'lost{enter}');
    expect(await screen.findByRole('alert')).toHaveTextContent('Not sent: offline');
    expect(screen.queryByText('sending…')).toBeNull();
    expect(log.typed).toEqual([]);
  });
});

describe('httpTransport resume', () => {
  it('asks for rows after the last one held, on every connect', () => {
    const urls: string[] = [];
    class ES { onopen = null; onerror: null | (() => void) = null; addEventListener() {} close() {} constructor(u: string) { urls.push(u); last = this; } }
    let last: ES;
    vi.useFakeTimers();
    let id: string | undefined;
    const close = httpTransport('/', { EventSource: ES as never }).events('m', 'w1:p1', { frames: true, after: () => id }, {});
    id = 'row 7';
    last!.onerror!();
    vi.advanceTimersByTime(1000);
    close();
    vi.useRealTimers();
    expect(urls).toEqual(['/api/machines/m/panes/w1%3Ap1/events?frames=1', '/api/machines/m/panes/w1%3Ap1/events?frames=1&after=row%207']);
  });
});
