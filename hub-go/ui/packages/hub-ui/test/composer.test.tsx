import { fireEvent, render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { Composer, isAttachable, slashMatches } from '../src/components/Composer';
import { webStorage } from '../src/storage';

const cmds = ['/compact', '/config', '/context', '/cost', '/clear', '/help'].map((name) => ({ name, description: name.slice(1) }));

describe('slash popup', () => {
  it('matches only a single leading /word', () => {
    expect(slashMatches('/co', cmds).map((c) => c.name)).toEqual(['/compact', '/config', '/context', '/cost']);
    expect(slashMatches('/compact', cmds)).toEqual([]);
    expect(slashMatches('hello /co', cmds)).toEqual([]);
    expect(slashMatches('/compact now', cmds)).toEqual([]);
  });
});

describe('Composer', () => {
  const setup = (onSend = vi.fn()) => {
    render(<Composer draftKey="t" storage={webStorage(() => sessionStorage, 'klark:')} commands={cmds} onFiles={() => {}} onSend={onSend} onKey={() => {}} />);
    return { onSend, box: screen.getByLabelText('Message') as HTMLTextAreaElement };
  };
  beforeEach(() => sessionStorage.clear());
  it('opens the popup on "/" and completes with Tab', async () => {
    const { box } = setup();
    await userEvent.type(box, '/com');
    expect(screen.getByRole('listbox')).toBeVisible();
    expect(screen.getAllByRole('option')[0]).toHaveTextContent('/compact');
    await userEvent.keyboard('{Tab}');
    expect(box.value).toBe('/compact ');
    expect(screen.getByRole('listbox', { hidden: true })).not.toBeVisible();
  });
  it('Escape closes the popup, Enter then sends the text as typed', async () => {
    const { box, onSend } = setup();
    await userEvent.type(box, '/com{Escape}');
    expect(screen.getByRole('listbox', { hidden: true })).not.toBeVisible();
    await userEvent.type(box, '{Enter}');
    expect(onSend).toHaveBeenCalledWith('/com');
  });
  it('Shift+Enter makes a new line; Send button sends', async () => {
    const { box, onSend } = setup();
    await userEvent.type(box, 'a{Shift>}{Enter}{/Shift}b');
    expect(box.value).toBe('a\nb');
    await userEvent.click(screen.getByRole('button', { name: 'Send' }));
    expect(onSend).toHaveBeenCalledWith('a\nb');
    expect(box.value).toBe('');
  });
  it('keeps the draft per pane', async () => {
    const { box } = setup();
    await userEvent.type(box, 'draft');
    expect(sessionStorage.getItem('klark:draft:t')).toBe('draft');
  });
});

describe('Composer attachments', () => {
  it('takes pasted and picked images, hides attach without onFiles', async () => {
    const onFiles = vi.fn();
    const { unmount } = render(<Composer draftKey="x" onSend={() => {}} onFiles={onFiles} />);
    const img = new File(['x'], 'a.png', { type: 'image/png' });
    await userEvent.upload(screen.getByLabelText('Attach a file', { selector: 'input' }), img);
    expect(onFiles).toHaveBeenCalledWith([img]);
    unmount();
    render(<Composer draftKey="y" onSend={() => {}} />);
    expect(screen.queryByRole('button', { name: 'Attach a file' })).toBeNull();
  });

  it('takes documents too: accept list, picked pdf, pasted docx, ignores other types', async () => {
    const onFiles = vi.fn();
    render(<Composer draftKey="d" onSend={() => {}} onFiles={onFiles} />);
    const input = screen.getByLabelText('Attach a file', { selector: 'input' });
    for (const t of ['image/*', '.pdf', '.txt', '.md', '.csv', '.json', '.yaml', '.yml', '.log', '.docx', '.xlsx', '.pptx', '.zip']) expect(input.getAttribute('accept')?.split(',')).toContain(t);
    const pdf = new File(['%PDF'], 'r.pdf', { type: 'application/pdf' });
    await userEvent.upload(input, pdf);
    expect(onFiles).toHaveBeenLastCalledWith([pdf]);
    const docx = new File(['x'], 'a.docx', { type: '' });
    const exe = new File(['x'], 'a.exe', { type: 'application/x-msdownload' });
    fireEvent.paste(screen.getByLabelText('Message'), { clipboardData: { files: [docx, exe] } });
    expect(onFiles).toHaveBeenLastCalledWith([docx]);
  });
});

describe('isAttachable', () => {
  it('accepts images and the document set by extension or type', () => {
    const f = (name: string, type = '') => ({ name, type });
    for (const x of [f('a.png', 'image/png'), f('x', 'image/heic'), f('a.PDF'), f('n.md'), f('d.csv'), f('c.yml'), f('s.xlsx'), f('p.pptx'), f('z.zip'), f('l.log'), f('x', 'application/pdf')]) expect(isAttachable(x)).toBe(true);
    for (const x of [f('a.exe'), f('a.svgz', 'application/octet-stream'), f('noext'), f('a.html', 'text/html')]) expect(isAttachable(x)).toBe(false);
  });
});
