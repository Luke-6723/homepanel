import type { ReactNode, SubmitEvent } from 'react';

import type { ApiError } from '../lib/api';
import { ErrorNotice } from './ErrorNotice';
import { Section } from './Section';
import { Button } from './ui/button';
import { CardPanel } from './ui/card';

interface FormCardProps {
  title: string;
  description?: ReactNode;
  action: string;
  error: ApiError | null;
  isBusy?: boolean;
  /** Read out when it changes, for example "Saved". */
  status?: ReactNode;
  onSubmit: () => void;
  children: ReactNode;
}

/** A form that is always on the page. */
export function FormCard(props: FormCardProps): ReactNode {
  const { title, description, action, error, isBusy = false, status, onSubmit, children } = props;

  const submit = (event: SubmitEvent<HTMLFormElement>): void => {
    event.preventDefault();
    onSubmit();
  };

  return (
    <Section title={title} description={description}>
      <CardPanel className="flex flex-1 flex-col">
        <form className="flex flex-1 flex-col gap-3.5" onSubmit={submit}>
          {children}
          {error !== null && <ErrorNotice error={error} />}
          <div className="mt-auto flex flex-wrap items-center gap-3 pt-1.5">
            <Button type="submit" variant="default" aria-disabled={isBusy}>
              {action}
            </Button>
            <span role="status" className="text-sm text-muted-foreground">
              {status}
            </span>
          </div>
        </form>
      </CardPanel>
    </Section>
  );
}
