import { useState } from 'react';
import type { ReactNode, SubmitEvent } from 'react';

import { ErrorNotice } from '../../components/ErrorNotice';
import { saveCompose } from './api';
import type { StackFiles } from './api';
import { useAction } from './useAction';

export interface EditFormProps {
  stack: string;
  files: StackFiles;
  onSaved: () => void;
  onCancel: () => void;
  /** Drops the edit and loads the file as it is now. */
  onReload: () => void;
}

export function ComposeForm(props: EditFormProps): ReactNode {
  const { stack, files, onSaved, onCancel, onReload } = props;
  const [text, setText] = useState(files.text);
  const { error, isBusy, run } = useAction();

  const save = (event: SubmitEvent<HTMLFormElement>): void => {
    event.preventDefault();
    run(async () => {
      await saveCompose(stack, files.text, text);
      onSaved();
    });
  };

  return (
    <form className="panel" onSubmit={save}>
      <label>
        Compose file
        <textarea
          className="docker-code"
          required
          spellCheck={false}
          autoCapitalize="none"
          value={text}
          onChange={(event) => {
            setText(event.target.value);
          }}
        />
      </label>
      {error !== null && <ErrorNotice error={error} />}
      <div className="row">
        <button type="submit" className="primary" aria-disabled={isBusy}>
          Save compose file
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
