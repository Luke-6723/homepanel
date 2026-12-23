import { useCallback, useState } from 'react';
import type { ReactNode } from 'react';

import { ConfirmDialog } from '../../components/ConfirmDialog';
import { ResourceView } from '../../components/ResourceView';
import { Skeleton } from '../../components/Skeleton';
import type { LoadOptions } from '../../lib/api';
import { useResource } from '../../lib/useResource';
import { fetchStack, removeStack } from './api';

interface RemoveStackDialogProps {
  stack: string;
  path: string | null;
  onClose: () => void;
}

export function RemoveStackDialog({ stack, path, onClose }: RemoveStackDialogProps): ReactNode {
  const [deletesVolumes, setDeletesVolumes] = useState(false);
  const load = useCallback((options: LoadOptions) => fetchStack(stack, options), [stack]);
  const detail = useResource(load);
  const volumes = detail.data?.volumes ?? [];

  const remove = async (typed: string): Promise<void> => {
    let lost: string[] = [];
    if (deletesVolumes) {
      lost = volumes;
    }
    await removeStack(stack, lost, typed);
  };

  return (
    <ConfirmDialog
      title={`Remove stack ${stack}?`}
      action="Remove stack"
      expected={stack}
      onConfirm={remove}
      onClose={onClose}
    >
      <p>
        Its containers and networks are removed. Files that a container wrote outside its volumes
        and mounted folders are lost. This cannot be undone.
      </p>
      <p>The files next to {path} stay.</p>
      <ResourceView
        resource={detail}
        name="remove-stack"
        skeleton={<Skeleton className="h-24 rounded-lg" />}
      >
        {() => (
          <>
            {volumes.length === 0 && <p>It has no volumes.</p>}
            {volumes.length > 0 && !deletesVolumes && <p>Its volumes are kept.</p>}
            {deletesVolumes && (
              <>
                <p>Everything in these volumes will be lost too.</p>
                <ul className="flex flex-col gap-1 wrap-anywhere">
                  {volumes.map((volume) => (
                    <li key={volume}>
                      <strong>{volume}</strong>
                    </li>
                  ))}
                </ul>
              </>
            )}
            {volumes.length > 0 && (
              <label className="choice">
                <input
                  type="checkbox"
                  checked={deletesVolumes}
                  onChange={(event) => {
                    setDeletesVolumes(event.target.checked);
                  }}
                />
                Also delete its volumes
              </label>
            )}
          </>
        )}
      </ResourceView>
    </ConfirmDialog>
  );
}
