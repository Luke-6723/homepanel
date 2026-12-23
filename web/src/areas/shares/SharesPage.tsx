import type { ReactNode } from 'react';

import { PageTitle } from '../../components/PageTitle';
import { ResourceView } from '../../components/ResourceView';
import { countOf } from '../../lib/format';
import { useResource } from '../../lib/useResource';
import { InstallSoftware } from '../updates/InstallSoftware';
import { fetchShares } from './api';
import type { SharesOverview } from './api';
import { NfsSection } from './NfsSection';
import { SambaSection } from './SambaSection';

function titleFor(overview: SharesOverview | null): string {
  if (overview === null) {
    return 'Shares';
  }
  const { samba, nfs } = overview;
  if (samba?.is_running === false) {
    return 'Samba is not running';
  }
  if (nfs?.is_running === false && nfs.exports.length > 0) {
    return 'The NFS server is not running';
  }

  const shares = samba?.shares.filter((share) => !share.is_special) ?? [];
  const count = shares.length + (nfs?.exports.length ?? 0);
  if (count === 0) {
    return 'Nothing is shared yet';
  }
  return `${countOf(count, 'folder is', 'folders are')} shared`;
}

export function SharesPage(): ReactNode {
  const shares = useResource(fetchShares);
  const { reload } = shares;

  return (
    <>
      <PageTitle area="Shares">{titleFor(shares.data)}</PageTitle>
      <ResourceView resource={shares}>
        {({ samba, nfs }) => (
          <>
            {samba !== null && <SambaSection samba={samba} onChanged={reload} />}
            {samba === null && (
              <section className="shares-section">
                <h2>Samba shares</h2>
                <p className="secondary">For Windows, macOS, Linux, phones and televisions.</p>
                <InstallSoftware software="samba" onInstalled={reload} />
              </section>
            )}
            {nfs !== null && <NfsSection nfs={nfs} onChanged={reload} />}
            {nfs === null && (
              <section className="shares-section">
                <h2>NFS exports</h2>
                <p className="secondary">For other Linux computers and media players.</p>
                <InstallSoftware software="nfs_server" onInstalled={reload} />
              </section>
            )}
          </>
        )}
      </ResourceView>
    </>
  );
}
