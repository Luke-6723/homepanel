import { screen } from '@testing-library/react';

/** The line below the page's name that states the situation. */
export function pageStatus(): string | null {
  const header = screen.getByRole('heading', { level: 1 }).closest('header');

  return header?.querySelector('[data-slot="page-status"]')?.textContent ?? null;
}
