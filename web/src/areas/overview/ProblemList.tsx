import type { ReactNode } from 'react';
import { Link } from 'react-router';

import type { Problem } from '../../lib/schemas';
import { areas } from '../registry';

const areaOfKind: Record<Problem['kind'], string> = {
  disk_health: 'storage',
  disk_space: 'storage',
  temperature: 'storage',
  no_redundancy: 'storage',
  storage_missing: 'storage',
  failed_unit: 'services',
  stopped_container: 'docker',
  security_updates: 'updates',
  reboot_needed: 'updates',
  no_alert_channel: 'alerts',
  alert_delivery: 'alerts',
  remote_access: 'remote-access',
};

const severityNames: Record<Problem['severity'], string> = {
  failed: 'Failed',
  warning: 'Warning',
};

function AreaLink({ problem }: { problem: Problem }): ReactNode {
  // The processor has no area of its own: its temperature is on this page.
  const isShownHere = problem.kind === 'temperature' && problem.subject === 'processor';
  const area = areas.find((candidate) => candidate.path === areaOfKind[problem.kind]);
  if (isShownHere || area === undefined) {
    return null;
  }

  return (
    <Link className="standalone-link" to={`/${area.path}`}>
      Open {area.name}
      <span className="visually-hidden"> for {problem.title}</span>
    </Link>
  );
}

export function ProblemList({ problems }: { problems: Problem[] }): ReactNode {
  if (problems.length === 0) {
    return <p>No problems were found. If something needs you, it will be listed here first.</p>;
  }

  return (
    <ul className="problems">
      {problems.map((problem) => (
        <li key={`${problem.kind} ${problem.subject}`}>
          <span className={`tag ${problem.severity}`}>{severityNames[problem.severity]}</span>
          <div className="problem-text">
            <strong>{problem.title}</strong>
            {problem.detail !== '' && <span className="secondary line">{problem.detail}</span>}
          </div>
          <AreaLink problem={problem} />
        </li>
      ))}
    </ul>
  );
}
