import type { ReactNode } from 'react';

import { ErrorNotice } from '../../components/ErrorNotice';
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
        <div className="notice" role="alert">
          <div className="notice-text">
            {isDown && (
              <p>
                The WireGuard interface {setup.interface} should be up, but it is not. Devices
                cannot connect.
              </p>
            )}
            {isChanged && (
              <>
                <p>
                  The files of {setup.interface} are not homepanel&apos;s version. They were changed
                  outside homepanel, or could not be written. Until you put homepanel&apos;s
                  version back, you can only revoke devices or turn remote access off. Keys are
                  hidden.
                </p>
                <pre>{setup.outside_change}</pre>
              </>
            )}
          </div>
          <button type="button" aria-disabled={isBusy} onClick={putBack}>
            {isChanged && 'Put back'}
            {!isChanged && 'Start again'}
          </button>
        </div>
      )}
      {error !== null && <ErrorNotice error={error} />}
      {setup.proxy === 'closed' && (
        <div className="hint">
          <span className="tag warning">Panel not reachable</span>
          <p>
            nginx does not let VPN devices open homepanel itself yet. Run the homepanel installer
            again with its nginx options. Other services on this server are not affected.
          </p>
        </div>
      )}
      {setup.proxy === 'no_nginx' && (
        <div className="hint">
          <span className="tag">Reverse proxy</span>
          <p>
            To open homepanel over the VPN, let {setup.networks.join(' and ')} in at your reverse
            proxy.
          </p>
        </div>
      )}
      {setup.is_ufw_enabled && (
        <div className="hint">
          <span className="tag warning">Firewall is on</span>
          <p>
            Ubuntu&apos;s firewall, ufw, is on. It must let in UDP port{' '}
            {String(setup.endpoint.port)}, and what comes in on {setup.interface}.
          </p>
        </div>
      )}
    </>
  );
}
