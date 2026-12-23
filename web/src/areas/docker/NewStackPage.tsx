import { useState } from 'react';
import type { ReactNode, SubmitEvent } from 'react';
import { Link, useNavigate } from 'react-router';

import { ErrorNotice } from '../../components/ErrorNotice';
import { PageTitle } from '../../components/PageTitle';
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

  const save = (event: SubmitEvent<HTMLFormElement>): void => {
    event.preventDefault();
    setIsSaved(false);
    run(async () => {
      await setStacksFolder(path);
      setIsSaved(true);
    });
  };

  return (
    <form className="panel" onSubmit={save}>
      <h2>Folder for new stacks</h2>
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
      <p id="folder-help" className="secondary">
        Each new stack gets a folder of its own in here. Stacks that exist already stay where they
        are.
      </p>
      {error !== null && <ErrorNotice error={error} />}
      <div className="row">
        <button type="submit" aria-disabled={isBusy}>
          Save folder
        </button>
        <span role="status">{isSaved && 'Saved'}</span>
      </div>
    </form>
  );
}

export function NewStackPage({ folder }: { folder: string }): ReactNode {
  const navigate = useNavigate();
  const [name, setName] = useState('');
  const [text, setText] = useState(EXAMPLE);
  const [variables, setVariables] = useState<EditedVariable[]>([]);
  const { error, isBusy, run } = useAction();

  const create = (event: SubmitEvent<HTMLFormElement>): void => {
    event.preventDefault();
    run(async () => {
      const created = await createStack(name, text, fromEdited(variables));
      await navigate(`/docker/stacks/${created}`);
    });
  };

  return (
    <>
      <PageTitle area="Docker">New stack</PageTitle>
      <Link className="standalone-link" to="/docker">
        Back to Docker
      </Link>
      <form className="panel" onSubmit={create}>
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
        <p id="name-help" className="secondary">
          Lower case letters, digits, - and _. The files go in {folder}/{name || 'NAME'}.
        </p>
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
        <h2>Environment values</h2>
        <p className="secondary">
          For passwords and other values that should not be in the compose file. Use one there as{' '}
          {'${NAME}'}.
        </p>
        <VariablesEditor variables={variables} onChange={setVariables} />
        {error !== null && <ErrorNotice error={error} />}
        <div className="row">
          <button type="submit" className="primary" aria-disabled={isBusy}>
            Create stack
          </button>
          <span className="secondary">It is checked first, and does not start yet.</span>
        </div>
      </form>
      <FolderForm folder={folder} />
    </>
  );
}
