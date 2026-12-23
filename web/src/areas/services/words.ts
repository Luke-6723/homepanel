import { countOf } from '../../lib/format';
import type { AccessRole, Outcome, Unit, UnitAction } from './api';

export const actionNames: Record<UnitAction, string> = {
  start: 'Start',
  stop: 'Stop',
  restart: 'Restart',
  enable: 'Start with the server',
  disable: 'Do not start with the server',
};

const done: Record<UnitAction, string> = {
  start: 'was started',
  stop: 'was stopped',
  restart: 'was restarted',
  enable: 'now starts with the server',
  disable: 'no longer starts with the server',
};

const scheduled: Partial<Record<UnitAction, string>> = {
  stop: 'stops now',
  restart: 'restarts now. This page connects again by itself',
};

export const startupNames: Record<Unit['startup'], string> = {
  enabled: 'Yes',
  disabled: 'No',
  masked: 'Blocked',
  fixed: 'When needed',
};

const roleRisks: Record<AccessRole, string> = {
  homepanel: 'This is homepanel itself. Without it, this panel does not work.',
  reverse_proxy: 'You reach homepanel through this service. Without it, this panel does not open.',
  ssh: 'SSH is another way into this server. Without it, you cannot sign in from a terminal.',
  network: 'The network of this server depends on this service. Without it, you may not reach it.',
};

const actionRisks: Partial<Record<UnitAction, string>> = {
  stop: 'It stays stopped until someone starts it, maybe only at the server itself.',
  restart: 'It is away for a moment. If it does not come back, you may lose access.',
  disable: 'It keeps running now, but does not come back after the next restart of the server.',
};

export function riskOf(unit: Unit, action: UnitAction): string[] {
  const risk = actionRisks[action];
  if (unit.access === null || risk === undefined) {
    return [];
  }

  const risks = [roleRisks[unit.access], risk];
  if (unit.access === 'homepanel' && action !== 'disable') {
    risks.push('Open terminals may close.');
  }
  return risks;
}

export function describeOutcome(unit: Unit, action: UnitAction, outcome: Outcome): string {
  let words = done[action];
  if (outcome === 'scheduled') {
    words = scheduled[action] ?? words;
  }

  return `${unit.name} ${words}.`;
}

export function actionsFor(unit: Unit): UnitAction[] {
  if (unit.kind === 'other') {
    return [];
  }

  const actions: UnitAction[] = [];
  if (unit.state === 'active' || unit.state === 'changing') {
    actions.push('restart', 'stop');
  } else if (unit.startup !== 'masked') {
    actions.push('start');
  }
  if (unit.startup === 'enabled') {
    actions.push('disable');
  }
  if (unit.startup === 'disabled') {
    actions.push('enable');
  }

  return actions;
}

export function titleFor(units: Unit[] | null): string {
  if (units === null) {
    return 'Services';
  }

  const failures = units.filter((unit) => unit.state === 'failed').length;
  if (failures === 0) {
    return 'No service has failed';
  }
  return `${countOf(failures, 'unit has', 'units have')} failed`;
}
