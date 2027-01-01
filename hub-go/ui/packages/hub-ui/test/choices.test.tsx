import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { ChoiceBar, choiceKeys } from '../src/components/ChoiceBar';
import { ChatRow } from '../src/components/ChatRow';
import { ChatView } from '../src/components/ChatView';
import { askAnswers, buildRows } from '../src/chat';
import type { Blocked, ChatItem } from '../src/types';

const agy: Blocked = {
  question: 'File access\nRead: /Users/me/notes/todo.md\nReason: outside workspace\n\nAllow access to this file?',
  choices: [{ key: '1', label: 'Yes, allow access' }, { key: '2', label: 'Yes, and always allow non-workspace access' }, { key: '3', label: 'No, deny access' }],
  selected: '1',
};

describe('choice prompts', () => {
  it('moves from the highlighted option with arrows, then enter', () => {
    expect(choiceKeys(agy, '1')).toEqual(['enter']);
    expect(choiceKeys(agy, '3')).toEqual(['down', 'down', 'enter']);
    expect(choiceKeys({ ...agy, selected: '3' }, '1')).toEqual(['up', 'up', 'enter']);
    expect(choiceKeys({ ...agy, selected: undefined }, '2')).toEqual(['2']);
    expect(choiceKeys(agy, '9')).toEqual([]);
  });
  it('renders buttons with the question and sends the keys on click', async () => {
    const sent: string[][] = [];
    render(<ChoiceBar blocked={agy} onKeys={(k) => { sent.push(k); }} />);
    expect(screen.getByText(/Allow access to this file\?/)).toBeInTheDocument();
    await userEvent.click(screen.getByRole('radio', { name: /No, deny access/ }));
    expect(screen.getByRole('button', { name: 'Esc' })).toBeDisabled(); // until the next state arrives
    expect(sent).toEqual([['down', 'down', 'enter']]);
    expect(screen.getByRole('radio', { name: /Yes, allow access/ })).toHaveClass('chosen');
  });
  it('renders nothing without choices', () => {
    const { container } = render(<ChoiceBar blocked={{ question: 'x', options: [] }} onKeys={() => {}} />);
    expect(container).toBeEmptyDOMElement();
  });
});

const single: Blocked = {
  question: 'Which storage?', step: '1/2', direct: true, nav: ['next', 'skip'], selected: '1',
  choices: [{ key: '1', label: 'SQLite', recommended: true }, { key: '2', label: 'Files' }, { key: '3', label: 'Write-in...', writeIn: true }],
};
const multi: Blocked = {
  question: 'Which platforms?', step: '2/2', direct: true, multi: true, nav: ['back', 'submit'], selected: '3',
  choices: [{ key: '1', label: 'macOS', checked: false }, { key: '2', label: 'Linux', checked: true }, { key: '3', label: 'Write-in...', writeIn: true }],
};
const setup = (blocked: Blocked, text = true) => {
  const sent: unknown[] = [];
  const view = render(<ChoiceBar blocked={blocked} onKeys={(k) => { sent.push(k); }} onText={text ? async (t) => { sent.push(t); } : undefined} />);
  return { sent, view };
};

describe('approvals and going back', () => {
  const edit: Blocked = {
    question: '/work/app/notes.md  +1 -1\n  1  -  - alpha\n  1  +  - omega\n\nAccept this file edit?', selected: '1',
    choices: [{ key: '1', label: 'Yes, accept this change' }, { key: '2', label: 'No, reject this change' }],
  };
  it('shows the whole edit and sends accept, reject and esc', async () => {
    for (const [name, keys] of [[/Yes, accept/, ['enter']], [/No, reject/, ['down', 'enter']], ['Esc', ['esc']]] as const) {
      const sent: string[][] = [];
      const v = render(<ChoiceBar blocked={edit} onKeys={(k) => { sent.push(k); }} />);
      expect(v.container.querySelector('.blocked-q')?.textContent).toBe(edit.question);
      await userEvent.click(screen.getByRole('button', { name }));
      expect(sent).toEqual([keys]);
      v.unmount();
    }
  });
  it('Back sends left, and the earlier pick is marked', async () => {
    const sent: string[][] = [];
    const v = render(<ChoiceBar blocked={{ ...single, step: '2/2', nav: ['back', 'skip', 'submit'] }} onKeys={(k) => { sent.push(k); }} />);
    await userEvent.click(screen.getByRole('button', { name: 'Back' }));
    expect(sent).toEqual([['left']]);
    v.rerender(<ChoiceBar blocked={{ ...single, selected: '2', choices: [{ key: '1', label: 'SQLite' }, { key: '2', label: 'Files', checked: true }] }} onKeys={() => {}} />);
    expect(screen.getByRole('radio', { name: /Files/ })).toHaveAttribute('aria-checked', 'true');
    expect(screen.getByRole('radio', { name: /SQLite/ })).toHaveAttribute('aria-checked', 'false');
  });
});

describe('question menus', () => {
  it('maps keys for direct and multi menus', () => {
    expect(choiceKeys(single, '2')).toEqual(['2']);
    expect(choiceKeys(multi, '1')).toEqual(['1']);
    expect(choiceKeys({ ...multi, direct: false }, '1')).toEqual(['up', 'up', 'space']);
    const many = { ...multi, selected: '9', choices: Array.from({ length: 11 }, (_, i) => ({ key: String(i + 1), label: 'x' })) };
    expect(choiceKeys(many, '11')).toEqual(['down', 'down', 'space']);
  });
  it('shows the step and badge, and locks after a press until the state changes', async () => {
    const { sent, view } = setup(single);
    expect(screen.getByText('Question 1 of 2')).toBeInTheDocument();
    expect(screen.getByText('Recommended')).toBeInTheDocument();
    await userEvent.click(screen.getByRole('radio', { name: /Files/ }));
    await userEvent.click(screen.getByRole('radio', { name: /SQLite/ }));
    expect(sent).toEqual([['2']]);
    view.rerender(<ChoiceBar blocked={multi} onKeys={() => {}} />);
    expect(screen.getByRole('checkbox', { name: /macOS/ })).toBeEnabled();
  });
  it('ticks at once, and submits without opening the write-in', async () => {
    const a = setup(multi);
    await userEvent.click(screen.getByRole('checkbox', { name: /macOS/ }));
    expect(screen.getByRole('checkbox', { name: /macOS/ })).toHaveAttribute('aria-checked', 'true');
    expect(a.sent).toEqual([['1']]);
    a.view.unmount();
    const b = setup(multi);
    await userEvent.click(screen.getByRole('button', { name: 'Submit' }));
    expect(b.sent).toEqual([['up', 'enter']]);
  });
  it('writes an answer: digit, text, enter', async () => {
    const { sent } = setup(single);
    await userEvent.type(screen.getByRole('textbox', { name: 'Write your answer' }), 'a folder');
    await userEvent.click(screen.getByRole('button', { name: 'Send' }));
    await waitFor(() => expect(sent).toEqual([['3'], ['ctrl+u'], 'a folder', ['enter']]));
  });
  it('only types when the field is already open, and Back is esc', async () => {
    const { sent, view } = setup({ ...single, writing: true, selected: '3', nav: ['back', 'submit'] });
    await userEvent.type(screen.getByRole('textbox'), 'a folder{Enter}');
    await waitFor(() => expect(sent).toEqual([['ctrl+u'], 'a folder', ['enter']]));
    view.unmount();
    const again = setup({ ...single, writing: true, nav: ['back'] });
    await userEvent.click(screen.getByRole('button', { name: 'Back' }));
    expect(again.sent).toEqual([['esc']]);
  });
  it('never presses enter after text that was not sent', async () => {
    const sent: unknown[] = [];
    render(<ChoiceBar blocked={{ ...single, writing: true }} onKeys={(k) => { sent.push(k); }} onText={async () => { throw new Error('offline'); }} />);
    await userEvent.type(screen.getByRole('textbox'), 'a folder{Enter}');
    expect(sent).not.toContainEqual(['enter']);
  });
  it('offers the write-in as an option without onText', async () => {
    const { sent } = setup(single, false);
    await userEvent.click(screen.getByRole('radio', { name: /Write-in/ }));
    expect(sent).toEqual([['3']]);
  });
});

const asked: ChatItem = { id: 'q', kind: 'tool_use', tool: 'question', toolUseId: 't1', questions: [
  { question: 'Which storage?', options: ['SQLite', 'Files'] }, { question: 'Which platforms?', options: ['macOS', 'Linux'], multi: true }] };
const answer = (text: string): ChatItem => ({ id: 'r', kind: 'tool_result', toolUseId: 't1', text });
const rowsOf = (items: ChatItem[]) => render(<>{buildRows(items).map((r) => <ChatRow key={r.key} row={r} />)}</>);

describe('answered questions', () => {
  it('reads agy\'s answers, a skipped one included', () => {
    rowsOf([asked, answer('A1: (Recommended) SQLite\nA2: User Skipped')]);
    expect(screen.getByText('SQLite')).toBeInTheDocument();
    expect(screen.getByText('Skipped')).toBeInTheDocument();
  });
  it('pairs a later result and keeps the row out of tool groups', () => {
    const rows = buildRows([{ id: 'a', kind: 'tool_use', tool: 'Read' }, asked, { id: 'b', kind: 'thinking', text: 'x' }, answer('A1: SQLite')]);
    expect(rows.map((r) => [r.kind, r.items.length])).toEqual([['tools', 1], ['ask', 2], ['tools', 1]]);
  });
  it('reads agy and claude answers', () => {
    const qs = ['Which storage?', 'Which platforms?'];
    expect(askAnswers(qs, 'A1: SQLite\nA2: macOS\nLinux')).toEqual(['SQLite', 'macOS, Linux']);
    expect(askAnswers(qs, 'Your questions have been answered: "Which storage?"="SQLite", "Which platforms?"="macOS, Linux". Go on.')).toEqual(['SQLite', 'macOS, Linux']);
    expect(askAnswers(qs, 'Duration: 37s\nA1: SQLite\nA2: User Skipped')).toEqual(['SQLite', undefined]);
    expect(askAnswers(qs, 'something else')).toBeNull();
  });
  it('shows answers, skipped, waiting and unknown results', () => {
    const a = rowsOf([asked, answer('A1: SQLite')]);
    expect(screen.getByText('SQLite')).toHaveClass('ask-a');
    expect(screen.getByText('Skipped')).toBeInTheDocument();
    a.unmount();
    const b = rowsOf([asked]);
    expect(screen.getAllByText('Waiting for your answer')).toHaveLength(2);
    b.unmount();
    rowsOf([asked, answer('cancelled')]);
    expect(screen.getByText('cancelled')).toHaveClass('ask-raw');
    expect(screen.queryByText('Skipped')).toBeNull();
  });
  it('leaves the waiting row to the open question menu', () => {
    const view = render(<ChatView items={[asked]} onKeys={() => {}} />);
    expect(screen.getAllByText('Waiting for your answer')).toHaveLength(2);
    view.rerender(<ChatView items={[asked]} blocked={single} onKeys={() => {}} />);
    expect(screen.queryByText('Waiting for your answer')).toBeNull();
  });
});

describe('OpenCode and Karya menus', () => {
  const permission: Blocked = {
    question: 'Permission required\n$ make', selected: '1',
    choices: [{ key: '1', label: 'Allow once', keys: ['enter'] }, { key: '2', label: 'Always allow', keys: ['right', 'enter'] }, { key: '3', label: 'Reject', keys: ['esc'] }],
  };
  it('presses the exact keys a choice names', async () => {
    expect(choiceKeys(permission, '2')).toEqual(['right', 'enter']);
    const sent: string[][] = [];
    render(<ChoiceBar blocked={permission} onKeys={(k) => { sent.push(k); }} />);
    await userEvent.click(screen.getByRole('button', { name: /Reject/ }));
    expect(sent).toEqual([['esc']]);
  });
  it('leaves a multi select with the key the menu names, because enter would tick', async () => {
    const sent: string[][] = [];
    render(<ChoiceBar onKeys={(k) => { sent.push(k); }} blocked={{ question: 'Which toppings?', multi: true, direct: true, nav: ['back', 'next', 'skip'], nextKey: 'right',
      choices: [{ key: '1', label: 'Cheese', checked: false }, { key: '2', label: 'Olives', checked: true }] }} />);
    await userEvent.click(screen.getByRole('button', { name: 'Next' }));
    expect(sent).toEqual([['right']]);
  });
  it('can go back from the review', () => {
    render(<ChoiceBar onKeys={() => {}} blocked={{ question: 'Size: Small', selected: '1', nav: ['back'], choices: [{ key: '1', label: 'Submit answers', keys: ['enter'] }] }} />);
    expect(screen.getByRole('button', { name: 'Back' })).toBeInTheDocument();
    expect(screen.getByRole('radio', { name: /Submit answers/ })).toBeInTheDocument();
  });
});
