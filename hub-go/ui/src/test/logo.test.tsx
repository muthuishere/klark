import { render, screen } from '@testing-library/react';
import { MemoryRouter } from 'react-router-dom';
import { expect, it, vi } from 'vitest';
import { AuthProvider } from '../auth';
import { Login } from '../pages/Login';

it('the sign-in page shows the klark logo', async () => {
  vi.stubGlobal('fetch', vi.fn(async (u: string) => new Response(JSON.stringify(String(u).includes('providers') ? { static: true } : {}), { status: String(u).includes('/me') ? 401 : 200 })));
  render(<MemoryRouter initialEntries={['/login']}><AuthProvider><Login /></AuthProvider></MemoryRouter>);
  expect(await screen.findByRole('img', { name: 'klark' })).toBeTruthy();
  vi.unstubAllGlobals();
});
