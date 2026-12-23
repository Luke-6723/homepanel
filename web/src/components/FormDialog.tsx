import type { ReactNode, SubmitEvent } from 'react';

import type { ApiError } from '../lib/api';
import { ErrorNotice } from './ErrorNotice';
import { Button } from './ui/button';
import { Dialog, DialogFooter, DialogPanel } from './ui/dialog';

interface FormDialogProps {
  title: string;
  /** The verb and object, for example "Save share". */
  action: string;
  error: ApiError | null;
  isBusy: boolean;
  onSubmit: () => void;
  onClose: () => void;
  children: ReactNode;
}

/** A form that opens over the page. It stays open when the server refuses what was typed. */
export function FormDialog(props: FormDialogProps): ReactNode {
  const { title, action, error, isBusy, onSubmit, onClose, children } = props;

  const submit = (event: SubmitEvent<HTMLFormElement>): void => {
    event.preventDefault();
    onSubmit();
  };

  return (
    <Dialog title={title} onClose={onClose}>
      <form className="flex min-h-0 flex-col" onSubmit={submit}>
        <DialogPanel>
          {children}
          {error !== null && <ErrorNotice error={error} />}
        </DialogPanel>
        <DialogFooter>
          <Button type="submit" variant="default" aria-disabled={isBusy}>
            {action}
          </Button>
        </DialogFooter>
      </form>
    </Dialog>
  );
}
