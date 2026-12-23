import { useEffect, useRef } from 'react';
import type { ReactNode, SubmitEvent } from 'react';

import { ErrorNotice } from '../../components/ErrorNotice';
import type { ApiError } from '../../lib/api';

interface FormPanelProps {
  title: string;
  children: ReactNode;
  /** The verb and object, for example "Save share". */
  action: string;
  error: ApiError | null;
  isSaving: boolean;
  onSubmit: () => void;
  onCancel: () => void;
}

/** A form that opens in the page. The heading gets focus, so the keyboard starts there. */
export function FormPanel(props: FormPanelProps): ReactNode {
  const { title, children, action, error, isSaving, onSubmit, onCancel } = props;
  const heading = useRef<HTMLHeadingElement>(null);

  useEffect(() => {
    heading.current?.focus();
  }, []);

  const submit = (event: SubmitEvent<HTMLFormElement>): void => {
    event.preventDefault();
    onSubmit();
  };

  return (
    <form className="panel shares-form" onSubmit={submit}>
      <h2 ref={heading} tabIndex={-1}>
        {title}
      </h2>
      {children}
      {error !== null && <ErrorNotice error={error} />}
      <div className="row">
        <button type="submit" className="primary" aria-disabled={isSaving}>
          {action}
        </button>
        <button type="button" onClick={onCancel}>
          Cancel
        </button>
        <span role="status">{isSaving && 'Saving'}</span>
      </div>
    </form>
  );
}
