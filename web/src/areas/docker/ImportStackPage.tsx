import { useState } from 'react';
import type { ReactNode } from 'react';
import { useNavigate, useSearchParams } from 'react-router';

import { PageTitle } from '../../components/PageTitle';
import { FormCard } from '../../components/FormCard';
import { importStack } from './api';
import { useAction } from './useAction';

export function ImportStackPage(): ReactNode {
  const navigate = useNavigate();
  const [search] = useSearchParams();
  const [path, setPath] = useState(search.get('path') ?? '');
  const { error, isBusy, run } = useAction();

  const start = (): void => {
    run(async () => {
      const name = await importStack(path);
      await navigate(`/docker/stacks/${name}`);
    });
  };

  return (
    <>
      <PageTitle area="Docker" title="Import a compose file" back="/docker" />
      <FormCard title="Compose file" action="Import" error={error} isBusy={isBusy} onSubmit={start}>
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
        <p id="path-help" className="text-sm text-muted-foreground">
          The file stays where it is and is not changed. Containers that already run from it keep
          running.
        </p>
      </FormCard>
    </>
  );
}
