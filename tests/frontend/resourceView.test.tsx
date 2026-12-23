import { render, screen } from '@testing-library/react';
import type { ReactElement } from 'react';
import { MemoryRouter } from 'react-router';
import { expect, test, vi } from 'vitest';

import { ResourceView } from '../../web/src/components/ResourceView';
import { ApiError } from '../../web/src/lib/api';
import type { Resource } from '../../web/src/lib/useResource';

function view(state: Partial<Resource<string>>, path = '/storage'): ReactElement {
  const resource = { data: null, error: null, reload: vi.fn(), ...state };

  return (
    <MemoryRouter key={path} initialEntries={[path]}>
      <ResourceView resource={resource} name="disks" skeleton={<p>placeholder</p>}>
        {(data) => <p>{data}</p>}
      </ResourceView>
    </MemoryRouter>
  );
}

function placeholderHeight(): string | undefined {
  return screen.getByText('placeholder').parentElement?.style.height;
}

test('a placeholder is as high as the data was the last time', () => {
  vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockReturnValue(
    new DOMRect(0, 0, 300, 420),
  );
  const { rerender } = render(view({}));
  expect(screen.getByRole('status').textContent).toBe('Loading');
  expect(placeholderHeight()).toBe('');

  rerender(view({ data: 'four disks' }));
  expect(screen.queryByText('placeholder')).toBeNull();

  rerender(view({}));
  expect(placeholderHeight()).toBe('420px');

  rerender(view({}, '/storage/disks'));
  expect(placeholderHeight()).toBe('');

  rerender(view({}));
  vi.stubGlobal('innerWidth', window.innerWidth + 200);
  rerender(view({}, '/storage'));
  expect(placeholderHeight()).toBe('');
});

test('an error takes the place of the placeholder', () => {
  render(view({ error: new ApiError('failed', 'The disks cannot be read.') }));

  expect(screen.queryByText('placeholder')).toBeNull();
  expect(screen.getByText('The disks cannot be read.')).toBeTruthy();
});
