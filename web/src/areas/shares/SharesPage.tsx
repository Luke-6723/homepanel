import type { ReactNode } from 'react';

import { PageTitle } from '../../components/PageTitle';
import { CardSkeleton } from '../../components/Skeleton';
import { ResourceView } from '../../components/ResourceView';
import { Section } from '../../components/Section';
import { CardPanel } from '../../components/ui/card';
import { countOf } from '../../lib/format';
import { isLoading, useResource } from '../../lib/useResource';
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
      <PageTitle area="Shares" isLoading={isLoading(shares)}>{titleFor(shares.data)}</PageTitle>
      <ResourceView
        resource={shares}
        name="shares"
        skeleton={
          <>
            <CardSkeleton />
            <CardSkeleton />
          </>
        }
      >
        {({ samba, nfs }) => (
          <>
            {samba !== null && <SambaSection samba={samba} onChanged={reload} />}
            {samba === null && (
              <Section title="Samba shares" description="For Windows, macOS, Linux, phones and televisions.">
                <CardPanel>
                  <InstallSoftware software="samba" onInstalled={reload} />
                </CardPanel>
              </Section>
            )}
            {nfs !== null && <NfsSection nfs={nfs} onChanged={reload} />}
            {nfs === null && (
              <Section title="NFS exports" description="For other Linux computers and media players.">
                <CardPanel>
                  <InstallSoftware software="nfs_server" onInstalled={reload} />
                </CardPanel>
              </Section>
            )}
          </>
        )}
      </ResourceView>
    </>
  );
}
