import { RotateCw } from 'lucide-react';
import { useState } from 'react';
import type { ReactNode } from 'react';

import { ConfirmDialog } from '../../components/ConfirmDialog';
import { Button } from '../../components/ui/button';
import { Notice } from '../../components/Notice';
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
    <>
      <Notice
        title="The server needs a restart to finish an update"
        action={
          !isRestarting &&
          !isInstalling && (
            <Button
              size="sm"
              onClick={() => {
                setIsAsking(true);
              }}
            >
              <RotateCw />
              Restart server
            </Button>
          )
        }
      >
        {packages.length > 0 && (
          <p className="text-muted-foreground">Needed by {packages.join(', ')}.</p>
        )}
        <p role="status">
          {isRestarting && 'The server is restarting. This page connects again by itself.'}
        </p>
      </Notice>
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
    </>
  );
}
