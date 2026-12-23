import { useEffect, useId, useRef, useState } from 'react';
import type { ReactNode, SubmitEvent } from 'react';

import { toApiError } from '../lib/api';
import type { ApiError } from '../lib/api';
import { ErrorNotice } from './ErrorNotice';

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

/** Show it by rendering it. The browser keeps focus inside and gives it back after. */
export function ConfirmDialog(props: ConfirmDialogProps): ReactNode {
  const { title, children, action, expected, onConfirm, onClose } = props;
  const dialog = useRef<HTMLDialogElement>(null);
  const headingId = useId();
  const [typed, setTyped] = useState('');
  const [error, setError] = useState<ApiError | null>(null);
  const [isBusy, setIsBusy] = useState(false);
  const isAllowed = !isBusy && (expected === undefined || typed === expected);

  useEffect(() => {
    dialog.current?.showModal();
  }, []);

  const confirm = (event: SubmitEvent<HTMLFormElement>): void => {
    event.preventDefault();
    if (!isAllowed) {
      return;
    }
    setIsBusy(true);
    setError(null);

    onConfirm(typed).then(
      () => {
        dialog.current?.close();
      },
      (reason: unknown) => {
        setError(toApiError(reason));
        setIsBusy(false);
      },
    );
  };

  return (
    <dialog ref={dialog} aria-labelledby={headingId} onClose={onClose}>
      <form className="dialog-body" onSubmit={confirm}>
        <h2 id={headingId}>{title}</h2>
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
        <div className="row">
          <button type="submit" className="danger" aria-disabled={!isAllowed}>
            {action}
          </button>
          <button
            type="button"
            onClick={() => {
              dialog.current?.close();
            }}
          >
            Cancel
          </button>
        </div>
      </form>
    </dialog>
  );
}
