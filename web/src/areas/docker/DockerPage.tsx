import type { ReactNode } from 'react';
import { Link, Route, Routes, useLocation } from 'react-router';

import { ErrorNotice } from '../../components/ErrorNotice';
import { Notice } from '../../components/Notice';
import { PageTitle } from '../../components/PageTitle';
import { CardSkeleton } from '../../components/Skeleton';
import { Measured, ResourceView } from '../../components/ResourceView';
import { Section } from '../../components/Section';
import { Card } from '../../components/ui/card';
import { ViewTabs } from '../../components/ViewTabs';
import { useLive } from '../../lib/useLive';
import { isLoading } from '../../lib/useResource';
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

const views = [
  { to: '/docker', name: 'Containers' },
  { to: '/docker/images', name: 'Images' },
  { to: '/docker/volumes', name: 'Volumes' },
  { to: '/docker/networks', name: 'Networks' },
];

function Stopped(): ReactNode {
  return (
    <Notice>
      <p>
        Docker is installed, but it does not answer. Start <strong>docker.service</strong> under{' '}
        <Link to="/services">Services</Link>. This page notices by itself.
      </p>
    </Notice>
  );
}

function StacksAndContainers({ overview }: { overview: Overview }): ReactNode {
  return (
    <>
      <StackTable overview={overview} />
      <Section title="Containers">
        <ContainerTable containers={overview.containers} />
      </Section>
    </>
  );
}

function OverviewPages({ overview }: { overview: Overview }): ReactNode {
  return (
    <>
      <PageTitle area="Docker">{titleFor(overview)}</PageTitle>
      <Measured name="docker">
        <ViewTabs label="Docker" views={views} />
        <Routes>
          <Route index element={<StacksAndContainers overview={overview} />} />
          <Route path="images" element={<ImageTable images={overview.images} />} />
          <Route path="volumes" element={<VolumeTable volumes={overview.volumes} />} />
          <Route path="networks" element={<NetworkTable networks={overview.networks} />} />
          <Route path="*" element={<NotFoundPage />} />
        </Routes>
      </Measured>
    </>
  );
}

export function DockerPage(): ReactNode {
  const live = useLive(overviewSchema, overviewPath);
  const overview = live.data;
  const engine = overview?.engine;
  const { pathname } = useLocation();
  const isView = views.some((view) => view.to === pathname);

  if (overview?.engine !== 'ready') {
    return (
      <>
        <PageTitle area="Docker" isLoading={isLoading(live)} {...(!isView && { back: '/docker' })}>
          {titleFor(live.data)}
        </PageTitle>
        <ResourceView
          resource={live}
          name="docker"
          skeleton={
            <>
              {isView && <ViewTabs label="Docker" views={views} />}
              <CardSkeleton />
              {pathname === '/docker' && <CardSkeleton />}
            </>
          }
        >
          {() => (
            <>
              {engine === 'stopped' && <Stopped />}
              {engine === 'missing' && (
                <Card className="p-5">
                  <InstallSoftware software="docker" onInstalled={live.reload} />
                </Card>
              )}
            </>
          )}
        </ResourceView>
      </>
    );
  }

  return (
    <>
      {live.error !== null && <ErrorNotice error={live.error} onRetry={live.reload} />}
      <Routes>
        <Route path="new-stack" element={<NewStackPage folder={overview.stacks_folder} />} />
        <Route path="import-stack" element={<ImportStackPage />} />
        <Route path="stacks/:name" element={<StackPage overview={overview} />} />
        <Route path="containers/:name/log" element={<LogPage />} />
        <Route path="*" element={<OverviewPages overview={overview} />} />
      </Routes>
    </>
  );
}
