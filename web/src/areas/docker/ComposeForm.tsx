import { useState } from 'react';
import type { ReactNode, SubmitEvent } from 'react';

import { ErrorNotice } from '../../components/ErrorNotice';
import { Button } from '../../components/ui/button';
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
    <form className="flex flex-col gap-3.5" onSubmit={save}>
      <label>
        Compose file
        <textarea
          className="h-105 w-full resize-y py-2.5 font-mono text-[13px] leading-normal"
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
      <div className="flex flex-wrap items-center gap-3">
        <Button type="submit" variant="default" aria-disabled={isBusy}>
          Save compose file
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
