import type { ReactNode } from 'react';
import { Link, NavLink, Route, Routes } from 'react-router';

import { PageTitle } from '../../components/PageTitle';
import { ResourceView } from '../../components/ResourceView';
import { useLive } from '../../lib/useLive';
import { NotFoundPage } from '../../pages/NotFoundPage';
import { InstallSoftware } from '../updates/InstallSoftware';
import { overviewPath, overviewSchema } from './api';
import type { Overview } from './api';
import { ContainerTable } from './ContainerTable';
import { titleFor } from './describe';
import { ImageTable } from './ImageTable';
import { ImportStackPage } from './ImportStackPage';
import { LogPage } from './LogPage';
import { NetworkTable } from './NetworkTable';
import { NewStackPage } from './NewStackPage';
import { StackPage } from './StackPage';
import { StackTable } from './StackTable';
import { VolumeTable } from './VolumeTable';

function Views(): ReactNode {
  return (
    <nav className="docker-views" aria-label="Docker">
      <NavLink to="/docker" end>
        Containers
      </NavLink>
      <NavLink to="/docker/images">Images</NavLink>
      <NavLink to="/docker/volumes">Volumes</NavLink>
      <NavLink to="/docker/networks">Networks</NavLink>
    </nav>
  );
}

function Stopped(): ReactNode {
  return (
    <p>
      Docker is installed, but it does not answer. Start <strong>docker.service</strong> under{' '}
      <Link to="/services">Services</Link>. This page notices by itself.
    </p>
  );
}

function StacksAndContainers({ overview }: { overview: Overview }): ReactNode {
  return (
    <>
      <StackTable overview={overview} />
      <section className="docker-section">
        <h2>Containers</h2>
        <ContainerTable containers={overview.containers} />
      </section>
    </>
  );
}

function OverviewPages({ overview }: { overview: Overview }): ReactNode {
  return (
    <>
      <PageTitle area="Docker">{titleFor(overview)}</PageTitle>
      <Views />
      <Routes>
        <Route index element={<StacksAndContainers overview={overview} />} />
        <Route path="images" element={<ImageTable images={overview.images} />} />
        <Route path="volumes" element={<VolumeTable volumes={overview.volumes} />} />
        <Route path="networks" element={<NetworkTable networks={overview.networks} />} />
        <Route path="*" element={<NotFoundPage />} />
      </Routes>
    </>
  );
}

export function DockerPage(): ReactNode {
  const live = useLive(overviewSchema, overviewPath);
  const engine = live.data?.engine;

  if (engine !== 'ready') {
    return (
      <>
        <PageTitle area="Docker">{titleFor(live.data)}</PageTitle>
        <ResourceView resource={live}>
          {() => (
            <>
              {engine === 'stopped' && <Stopped />}
              {engine === 'missing' && (
                <InstallSoftware software="docker" onInstalled={live.reload} />
              )}
            </>
          )}
        </ResourceView>
      </>
    );
  }

  return (
    <ResourceView resource={live}>
      {(overview) => (
        <Routes>
          <Route path="new-stack" element={<NewStackPage folder={overview.stacks_folder} />} />
          <Route path="import-stack" element={<ImportStackPage />} />
          <Route path="stacks/:name" element={<StackPage overview={overview} />} />
          <Route path="containers/:name/log" element={<LogPage />} />
          <Route path="*" element={<OverviewPages overview={overview} />} />
        </Routes>
      )}
    </ResourceView>
  );
}
