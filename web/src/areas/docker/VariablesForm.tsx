import { useState } from 'react';
import type { ReactNode, SubmitEvent } from 'react';

import { ErrorNotice } from '../../components/ErrorNotice';
import { saveVariables } from './api';
import type { EditFormProps } from './ComposeForm';
import { useAction } from './useAction';
import { fromEdited, toEdited, VariablesEditor } from './VariablesEditor';

export function VariablesForm(props: EditFormProps): ReactNode {
  const { stack, files, onSaved, onCancel, onReload } = props;
  const [variables, setVariables] = useState(() => toEdited(files.variables));
  const { error, isBusy, run } = useAction();

  const save = (event: SubmitEvent<HTMLFormElement>): void => {
    event.preventDefault();
    run(async () => {
      await saveVariables(stack, files.variables_text, fromEdited(variables));
      onSaved();
    });
  };

  return (
    <form className="panel" onSubmit={save}>
      <p className="secondary">
        A value is used exactly as you type it. Comments in the file are kept.
      </p>
      <VariablesEditor variables={variables} onChange={setVariables} />
      {error !== null && <ErrorNotice error={error} />}
      <div className="row">
        <button type="submit" className="primary" aria-disabled={isBusy}>
          Save values
        </button>
        <button type="button" onClick={onCancel}>
          Cancel
        </button>
        {error?.code === 'changed_outside' && (
          <button type="button" onClick={onReload}>
            Drop my edit and load the new file
          </button>
        )}
      </div>
    </form>
  );
}
