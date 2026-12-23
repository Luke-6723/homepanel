import { countOf } from '../../lib/format';
import type { Container, Overview } from './api';

const statusNames: Record<Container['status'], string> = {
  created: 'Never started',
  running: 'Running',
  paused: 'Paused',
  restarting: 'Keeps restarting',
  removing: 'Being removed',
  exited: 'Stopped',
  dead: 'Broken',
};

export function isActive(container: Container): boolean {
  return ['running', 'paused', 'restarting'].includes(container.status);
}

export function needsAttention(container: Container): boolean {
  const isBroken = container.status === 'restarting' || container.status === 'dead';

  return isBroken || container.is_unhealthy || (container.error !== '' && !isActive(container));
}

export function statusName(container: Container): string {
  if (container.is_unhealthy && container.status === 'running') {
    return 'Running, unhealthy';
  }

  return statusNames[container.status];
}

/** When the present status began, in Unix seconds. */
export function statusSince(container: Container): number | null {
  let time = container.finished_at;
  if (container.status === 'running' || container.status === 'paused') {
    time = container.started_at;
  }
  if (time === null) {
    return null;
  }

  return Date.parse(time) / 1000;
}

export function runningCount(containers: Container[]): string {
  if (containers.length === 0) {
    return 'No containers';
  }
  const running = containers.filter((container) => container.status === 'running');

  return `${String(running.length)} of ${countOf(containers.length, 'container', 'containers')} running`;
}

export function titleFor(overview: Overview | null): string {
  if (overview === null) {
    return 'Docker';
  }
  if (overview.engine === 'missing') {
    return 'Docker is not installed';
  }
  if (overview.engine === 'stopped') {
    return 'Docker is not running';
  }

  const failing = overview.containers.filter(needsAttention).length;
  if (failing > 0) {
    return `${countOf(failing, 'container needs', 'containers need')} attention`;
  }
  return runningCount(overview.containers);
}

export function usedBy(names: string[]): string {
  if (names.length === 0) {
    return 'Not used';
  }

  return names.join(', ');
}
