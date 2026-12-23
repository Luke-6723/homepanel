import type { ReactNode } from 'react';
import { Link } from 'react-router';

import type { Overview, Stack } from './api';
import { needsAttention, runningCount } from './describe';

function StackRow({ stack, overview }: { stack: Stack; overview: Overview }): ReactNode {
  const { name, path } = stack;
  const containers = overview.containers.filter((container) => container.stack === name);
  const job = overview.jobs.findLast((known) => known.stack === name);
  const isFailing = stack.file_error !== null || containers.some(needsAttention);

  return (
    <tr>
      <th scope="row">
        {name}
        {path !== null && <span className="secondary line">{path}</span>}
      </th>
      <td>
        {runningCount(containers)}
        {job?.status === 'running' && <span className="secondary line">Now: {job.title}</span>}
        {job?.status === 'interrupted' && (
          <>
            <span className="tag failed">Interrupted</span>
            <span className="secondary line docker-path">{job.title}</span>
          </>
        )}
        {isFailing && <span className="tag failed">Needs attention</span>}
      </td>
      <td>
        {stack.is_managed && (
          <Link className="standalone-link" to={`/docker/stacks/${name}`} aria-label={`Open ${name}`}>
            Open
          </Link>
        )}
        {!stack.is_managed && path !== null && (
          <Link
            className="standalone-link"
            to={`/docker/import-stack?path=${encodeURIComponent(path)}`}
            aria-label={`Import ${name}`}
          >
            Import
          </Link>
        )}
      </td>
    </tr>
  );
}

export function StackTable({ overview }: { overview: Overview }): ReactNode {
  return (
    <section className="docker-section">
      <h2>Stacks</h2>
      {!overview.has_compose && (
        <p className="notice">
          Docker Compose is missing, so stacks cannot be changed. It is a plugin that comes from
          where Docker came from.
        </p>
      )}
      {overview.stacks.length === 0 && (
        <p>There are no stacks yet. A stack is a group of containers described in one file.</p>
      )}
      {overview.stacks.length > 0 && (
        <table className="docker-table">
          <thead>
            <tr>
              <th scope="col">Stack</th>
              <th scope="col">Status</th>
              <th scope="col">Action</th>
            </tr>
          </thead>
          <tbody>
            {overview.stacks.map((stack) => (
              <StackRow key={stack.name} stack={stack} overview={overview} />
            ))}
          </tbody>
        </table>
      )}
      <div className="row">
        <Link className="docker-button primary" to="/docker/new-stack">
          New stack
        </Link>
        <Link className="docker-button" to="/docker/import-stack">
          Import a compose file
        </Link>
      </div>
    </section>
  );
}
