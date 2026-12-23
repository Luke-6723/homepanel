import { useState } from 'react';
import type { ReactNode, SubmitEvent } from 'react';

import { ErrorNotice } from '../../components/ErrorNotice';
import { Button } from '../../components/ui/button';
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
    <form className="flex flex-col gap-3.5" onSubmit={save}>
      <p className="text-sm text-muted-foreground">
        A value is used exactly as you type it. Comments in the file are kept.
      </p>
      <VariablesEditor variables={variables} onChange={setVariables} />
      {error !== null && <ErrorNotice error={error} />}
      <div className="flex flex-wrap items-center gap-3">
        <Button type="submit" variant="default" aria-disabled={isBusy}>
          Save values
        </Button>
        <Button onClick={onCancel}>
          Cancel
        </Button>
        {error?.code === 'changed_outside' && (
          <Button onClick={onReload}>
            Drop my edit and load the new file
          </Button>
        )}
      </div>
    </form>
  );
}
