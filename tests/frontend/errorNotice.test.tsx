import { render, screen } from '@testing-library/react';
import { expect, test } from 'vitest';

import { ErrorNotice } from '../../web/src/components/ErrorNotice';
import { ApiError } from '../../web/src/lib/api';

test('a file difference is shown as it is', () => {
  const difference = '-shared = no\n+shared = yes\n';

  render(<ErrorNotice error={new ApiError('changed_outside', 'Nothing was saved.', difference)} />);

  expect(screen.getByRole('alert').querySelector('pre')?.textContent).toBe(difference);
});
