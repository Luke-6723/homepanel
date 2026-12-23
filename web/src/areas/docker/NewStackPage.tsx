import { useState } from 'react';
import type { ReactNode } from 'react';
import { useNavigate } from 'react-router';

import { PageTitle } from '../../components/PageTitle';
import { FormCard } from '../../components/FormCard';
import { createStack, setStacksFolder } from './api';
import { useAction } from './useAction';
import { fromEdited, VariablesEditor } from './VariablesEditor';
import type { EditedVariable } from './VariablesEditor';

const EXAMPLE = `services:
  app:
    image: nginx:alpine
    restart: unless-stopped
    ports:
      - "8080:80"
`;

function FolderForm({ folder }: { folder: string }): ReactNode {
  const [path, setPath] = useState(folder);
  const [isSaved, setIsSaved] = useState(false);
  const { error, isBusy, run } = useAction();

  const save = (): void => {
    setIsSaved(false);
    run(async () => {
      await setStacksFolder(path);
      setIsSaved(true);
    });
  };

  return (
    <FormCard
      title="Folder for new stacks"
      action="Save folder"
      error={error}
      isBusy={isBusy}
      status={isSaved && 'Saved'}
      onSubmit={save}
    >
      <label>
        Folder
        <input
          required
          autoCapitalize="none"
          spellCheck={false}
          aria-describedby="folder-help"
          value={path}
          onChange={(event) => {
            setPath(event.target.value);
            setIsSaved(false);
          }}
        />
      </label>
      <p id="folder-help" className="text-sm text-muted-foreground">
        Each new stack gets a folder of its own in here. Stacks that exist already stay where they
        are.
      </p>
    </FormCard>
  );
}

export function NewStackPage({ folder }: { folder: string }): ReactNode {
  const navigate = useNavigate();
  const [name, setName] = useState('');
  const [text, setText] = useState(EXAMPLE);
  const [variables, setVariables] = useState<EditedVariable[]>([]);
  const { error, isBusy, run } = useAction();

  const create = (): void => {
    run(async () => {
      const created = await createStack(name, text, fromEdited(variables));
      await navigate(`/docker/stacks/${created}`);
    });
  };

  return (
    <>
      <PageTitle area="Docker" title="New stack" back="/docker" />
      <FormCard
        title="Stack"
        action="Create stack"
        error={error}
        isBusy={isBusy}
        status="It is checked first, and does not start yet."
        onSubmit={create}
      >
        <label>
          Name
          <input
            required
            autoComplete="off"
            autoCapitalize="none"
            spellCheck={false}
            maxLength={63}
            pattern="[a-z0-9][a-z0-9_\-]*"
            title="Lower case letters, digits, - and _"
            aria-describedby="name-help"
            value={name}
            onChange={(event) => {
              setName(event.target.value);
            }}
          />
        </label>
        <p id="name-help" className="text-sm text-muted-foreground">
          Lower case letters, digits, - and _. The files go in {folder}/{name || 'NAME'}.
        </p>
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
        <h3 className="mt-2 text-sm font-semibold">Environment values</h3>
        <p className="text-sm text-muted-foreground">
          For passwords and other values that should not be in the compose file. Use one there as{' '}
          {'${NAME}'}.
        </p>
        <VariablesEditor variables={variables} onChange={setVariables} />
      </FormCard>
      <FolderForm folder={folder} />
    </>
  );
}
