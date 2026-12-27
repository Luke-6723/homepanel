import type { ReactNode } from 'react';

import { ErrorNotice } from '../../components/ErrorNotice';
import { Notice } from '../../components/Notice';
import { Button } from '../../components/ui/button';
import { repair } from './api';
import type { Setup } from './api';
import { useChange } from './useChange';

interface NoticesProps {
  setup: Setup;
  onChange: () => void;
}

/** What stands in the way of remote access, each with what to do about it. */
export function Notices({ setup, onChange }: NoticesProps): ReactNode {
  const { isBusy, error, run } = useChange();
  const isDown = setup.state === 'down';
  const isChanged = setup.outside_change !== null;

  const putBack = (): void => {
    run(async () => {
      await repair().finally(onChange);
    });
  };

  return (
    <>
      {(isDown || isChanged) && (
        <Notice
          variant="error"
          role="alert"
          action={
            <Button size="sm" aria-disabled={isBusy} onClick={putBack}>
              {isChanged && 'Put back'}
              {!isChanged && 'Start again'}
            </Button>
          }
        >
          {isDown && (
            <p>
              The WireGuard interface {setup.interface} should be up, but it is not. Devices cannot
              connect.
            </p>
          )}
          {isChanged && (
            <>
              <p>
                The files of {setup.interface} are not homepanel&apos;s version. They were changed
                outside homepanel, or could not be written. Until you put homepanel&apos;s version
                back, you can only revoke devices or turn remote access off. Keys are hidden.
              </p>
              <pre className="mt-2">{setup.outside_change}</pre>
            </>
          )}
        </Notice>
      )}
      {error !== null && <ErrorNotice error={error} />}
      {setup.proxy === 'closed' && (
        <Notice title="Panel not reachable">
          <p>
            nginx does not let VPN devices open homepanel itself yet. Run the homepanel installer
            again with its nginx options. Other services on this server are not affected.
          </p>
        </Notice>
      )}
      {setup.proxy === 'refused' && (
        <Notice title="Panel not reachable">
          <p>
            Your reverse proxy does not let VPN devices open homepanel yet. Allow{' '}
            {setup.networks.join(' and ')} there. In Nginx Proxy Manager, add this to the access list
            that homepanel&apos;s proxy host uses.
          </p>
        </Notice>
      )}
      {setup.proxy === 'unknown' && setup.state === 'up' && (
        <Notice variant="info" title="Reverse proxy">
          <p>
            homepanel could not check whether VPN devices can open it. Your reverse proxy must let{' '}
            {setup.networks.join(' and ')} in.
          </p>
        </Notice>
      )}
      {setup.is_ufw_enabled && (
        <Notice title="Firewall is on">
          <p>
            Ubuntu&apos;s firewall, ufw, is on. It must let in UDP port{' '}
            {String(setup.endpoint.port)}, and what comes in on {setup.interface}.
          </p>
        </Notice>
      )}
    </>
  );
}
