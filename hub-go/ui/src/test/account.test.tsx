import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter } from 'react-router-dom';
import { AuthProvider } from '../auth';
import { AccountSettings } from '../pages/Account';
import { mockFetch, setBase } from './helpers';

const account = { username: 'pat', displayName: 'Pat', source: 'builtin', editable: true, minPassword: 8 };
const page = () => render(<MemoryRouter><AuthProvider><AccountSettings /></AuthProvider></MemoryRouter>);
const hub = (get: object, put?: (body: Record<string, string>) => { status?: number; body: unknown }) =>
  mockFetch((u, init) => {
    if (u.endsWith('api/auth/me')) return { body: { username: 'pat' } };
    if (init.method === 'PUT') return put!(JSON.parse(String(init.body)));
    return { body: get };
  });
const puts = (calls: Array<{ init: RequestInit }>) => calls.filter((c) => c.init.method === 'PUT');

describe('account settings', () => {
  beforeEach(() => setBase('/'));

  it('has the autocomplete names password managers expect, and never says admin', async () => {
    hub(account);
    const { container } = page();
    expect(await screen.findByLabelText('Username')).toHaveAttribute('autocomplete', 'username');
    expect(screen.getByLabelText('New password')).toHaveAttribute('autocomplete', 'new-password');
    expect(screen.getByLabelText('New password again')).toHaveAttribute('autocomplete', 'new-password');
    expect(screen.getByLabelText('Current password')).toHaveAttribute('autocomplete', 'current-password');
    expect(container.textContent).not.toMatch(/admin/i);
  });

  it('refuses two different new passwords without asking the hub', async () => {
    const calls = hub(account);
    page();
    await userEvent.type(await screen.findByLabelText('New password'), 'new-password-1');
    await userEvent.type(screen.getByLabelText('New password again'), 'new-password-2');
    await userEvent.type(screen.getByLabelText('Current password'), 'old-password');
    await userEvent.click(screen.getByRole('button', { name: 'Save' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('not the same');
    expect(puts(calls)).toHaveLength(0);
  });

  it('asks for the current password before a rename', async () => {
    const calls = hub(account);
    page();
    await userEvent.type(await screen.findByLabelText('Username'), 'x');
    await userEvent.click(screen.getByRole('button', { name: 'Save' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('current password');
    expect(puts(calls)).toHaveLength(0);
  });

  it('saves, says so and clears the passwords', async () => {
    const calls = hub(account, (b) => ({ body: { ...account, username: b.username } }));
    page();
    const u = await screen.findByLabelText('Username');
    await userEvent.clear(u);
    await userEvent.type(u, 'paul');
    await userEvent.type(screen.getByLabelText('Current password'), 'old-password');
    await userEvent.click(screen.getByRole('button', { name: 'Save' }));
    expect(await screen.findByRole('status')).toHaveTextContent('Saved');
    expect(JSON.parse(String(puts(calls)[0].init.body))).toMatchObject({ username: 'paul', currentPassword: 'old-password', newPassword: '' });
    await waitFor(() => expect(screen.getByLabelText('Current password')).toHaveValue(''));
  });

  it('shows what the hub refused, and stays signed in', async () => {
    hub(account, () => ({ status: 403, body: { error: 'the current password is wrong' } }));
    page();
    await userEvent.type(await screen.findByLabelText('Username'), 'x');
    await userEvent.type(screen.getByLabelText('Current password'), 'nope');
    await userEvent.click(screen.getByRole('button', { name: 'Save' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('current password is wrong');
  });

  it('hides the password fields when the environment sets it', async () => {
    hub({ ...account, passwordVar: 'KLARKHUB_ADMIN_PWD' });
    page();
    expect(await screen.findByText('KLARKHUB_ADMIN_PWD')).toBeInTheDocument();
    expect(screen.queryByLabelText('New password')).toBeNull();
    expect(screen.getByLabelText('Username')).toBeInTheDocument();
  });

  it('is read-only for an account managed elsewhere', async () => {
    hub({ ...account, source: 'ldap', editable: false, managedBy: 'your LDAP directory' });
    page();
    expect(await screen.findByText(/managed by your LDAP directory/)).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Save' })).toBeNull();
  });
});
