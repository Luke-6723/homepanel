import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeAll, expect, test, vi } from 'vitest';

import { ConfirmDialog } from '../../web/src/components/ConfirmDialog';
import { ApiError } from '../../web/src/lib/api';

// jsdom has no modal dialogs.
beforeAll(() => {
  HTMLDialogElement.prototype.showModal = function showModal(): void {
    this.open = true;
  };
  HTMLDialogElement.prototype.close = function close(): void {
    this.open = false;
    this.dispatchEvent(new Event('close'));
  };
});

function open(onConfirm: (typed: string) => Promise<void>): () => void {
  const onClose = vi.fn();
  render(
    <ConfirmDialog
      title="Remove the volume data?"
      action="Remove volume"
      expected="data"
      onConfirm={onConfirm}
      onClose={onClose}
    >
      <p>All files in it are lost.</p>
    </ConfirmDialog>,
  );

  return onClose;
}

test('nothing happens until the right text is typed', async () => {
  const user = userEvent.setup();
  const onConfirm = vi.fn(() => Promise.resolve());
  const onClose = open(onConfirm);

  await user.type(screen.getByRole('textbox'), 'dat{Enter}');
  await user.click(screen.getByRole('button', { name: 'Remove volume' }));
  expect(onConfirm).not.toHaveBeenCalled();
  await user.type(screen.getByRole('textbox'), 'a{Enter}');

  expect(onConfirm).toHaveBeenCalledExactlyOnceWith('data');
  expect(onClose).toHaveBeenCalled();
});

test('a failure stays in the dialog', async () => {
  const user = userEvent.setup();
  const onClose = open(() => Promise.reject(new ApiError('internal', 'The volume is in use.')));

  await user.type(screen.getByRole('textbox'), 'data{Enter}');

  expect((await screen.findByRole('alert')).textContent).toContain('The volume is in use.');
  expect(onClose).not.toHaveBeenCalled();
});
