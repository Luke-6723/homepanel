import { useState } from 'react';
import type { ReactNode } from 'react';

import { ConfirmDialog } from '../../components/ConfirmDialog';
import { restartServer } from './api';

interface RestartNoticeProps {
  packages: string[];
  isInstalling: boolean;
}

export function RestartNotice({ packages, isInstalling }: RestartNoticeProps): ReactNode {
  const [isAsking, setIsAsking] = useState(false);
  const [isRestarting, setIsRestarting] = useState(false);

  const restart = async (): Promise<void> => {
    await restartServer();
    setIsRestarting(true);
  };

  return (
    <div className="notice warning-notice">
      <div className="notice-text">
        <strong>The server needs a restart to finish an update</strong>
        {packages.length > 0 && <p>Needed by {packages.join(', ')}.</p>}
        <p role="status">
          {isRestarting && 'The server is restarting. This page connects again by itself.'}
        </p>
      </div>
      {!isRestarting && !isInstalling && (
        <button
          type="button"
          onClick={() => {
            setIsAsking(true);
          }}
        >
          Restart server
        </button>
      )}
      {isAsking && (
        <ConfirmDialog
          title="Restart the server?"
          action="Restart server"
          onConfirm={restart}
          onClose={() => {
            setIsAsking(false);
          }}
        >
          <p>
            Every service, container and share stops, and starts again with the server. You cannot
            reach this panel for a few minutes.
          </p>
        </ConfirmDialog>
      )}
    </div>
  );
}
