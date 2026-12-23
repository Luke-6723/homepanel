import { useState } from 'react';
import type { ReactNode, SubmitEvent } from 'react';

import { toApiError } from '../lib/api';
import type { ApiError } from '../lib/api';
import { ErrorNotice } from './ErrorNotice';
import { Button } from './ui/button';
import { Dialog, DialogFooter, DialogPanel } from './ui/dialog';

interface ConfirmDialogProps {
  title: string;
  /** Says what will happen and names everything that will be lost. */
  children: ReactNode;
  /** The verb and object, for example "Remove volume". */
  action: string;
  /** What the user must type first. Needed for every action that destroys data. */
  expected?: string;
  /** Gets the typed text, which the server checks again. */
  onConfirm: (typed: string) => Promise<void>;
  onClose: () => void;
}

/** Show it by rendering it. */
export function ConfirmDialog(props: ConfirmDialogProps): ReactNode {
  const { title, children, action, expected, onConfirm, onClose } = props;
  const [typed, setTyped] = useState('');
  const [error, setError] = useState<ApiError | null>(null);
  const [isBusy, setIsBusy] = useState(false);
  const isAllowed = !isBusy && (expected === undefined || typed === expected);

  const confirm = (event: SubmitEvent<HTMLFormElement>): void => {
    event.preventDefault();
    if (!isAllowed) {
      return;
    }
    setIsBusy(true);
    setError(null);

    onConfirm(typed).then(onClose, (reason: unknown) => {
      setError(toApiError(reason));
      setIsBusy(false);
    });
  };

  return (
    <Dialog title={title} onClose={onClose}>
      <form className="flex min-h-0 flex-col" onSubmit={confirm}>
        <DialogPanel>
          {children}
          {expected !== undefined && (
            <label>
              <span>
                Type <strong>{expected}</strong> to confirm
              </span>
              <input
                autoComplete="off"
                autoCapitalize="none"
                spellCheck={false}
                value={typed}
                onChange={(event) => {
                  setTyped(event.target.value);
                }}
              />
            </label>
          )}
          {error !== null && <ErrorNotice error={error} />}
        </DialogPanel>
        <DialogFooter>
          <Button type="submit" variant="destructive" aria-disabled={!isAllowed}>
            {action}
          </Button>
        </DialogFooter>
      </form>
    </Dialog>
  );
}
