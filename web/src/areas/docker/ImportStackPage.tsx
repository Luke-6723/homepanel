import { useState } from 'react';
import type { ReactNode, SubmitEvent } from 'react';
import { Link, useNavigate, useSearchParams } from 'react-router';

import { ErrorNotice } from '../../components/ErrorNotice';
import { PageTitle } from '../../components/PageTitle';
import { importStack } from './api';
import { useAction } from './useAction';

export function ImportStackPage(): ReactNode {
  const navigate = useNavigate();
  const [search] = useSearchParams();
  const [path, setPath] = useState(search.get('path') ?? '');
  const { error, isBusy, run } = useAction();

  const start = (event: SubmitEvent<HTMLFormElement>): void => {
    event.preventDefault();
    run(async () => {
      const name = await importStack(path);
      await navigate(`/docker/stacks/${name}`);
    });
  };

  return (
    <>
      <PageTitle area="Docker">Import a compose file</PageTitle>
      <Link className="standalone-link" to="/docker">
        Back to Docker
      </Link>
      <form className="panel" onSubmit={start}>
        <label>
          Full path on the server
          <input
            required
            placeholder="/srv/media/compose.yaml"
            autoCapitalize="none"
            spellCheck={false}
            aria-describedby="path-help"
            value={path}
            onChange={(event) => {
              setPath(event.target.value);
            }}
          />
        </label>
        <p id="path-help" className="secondary">
          The file stays where it is and is not changed. Containers that already run from it keep
          running.
        </p>
        {error !== null && <ErrorNotice error={error} />}
        <button type="submit" className="primary fit" aria-disabled={isBusy}>
          Import
        </button>
      </form>
    </>
  );
}
