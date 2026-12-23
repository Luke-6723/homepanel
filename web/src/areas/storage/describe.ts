import { countOf } from '../../lib/format';
import type { Disk, Overview, Reading, Space } from './api';

export const BYTES_PER_GIB = 2 ** 30;

const policyNames: Record<string, string> = {
  mfs: 'The disk with the most free space',
  lus: 'The disk with the least used space',
  pfrd: 'Any disk, more often one with more free space',
  rand: 'Any disk, at random',
  ff: 'The first disk in the list that has room',
  lfs: 'The fullest disk that still has room',
  epmfs: 'Disks that already have the folder: most free space',
  eplus: 'Disks that already have the folder: least used space',
  eppfrd: 'Disks that already have the folder: at random by free space',
  epff: 'Disks that already have the folder: the first with room',
  eplfs: 'Disks that already have the folder: the fullest with room',
  mspmfs: 'Keep folders together if possible: most free space',
  msplus: 'Keep folders together if possible: least used space',
  msppfrd: 'Keep folders together if possible: at random by free space',
};

export function policyName(policy: string): string {
  return policyNames[policy] ?? `Set outside homepanel: ${policy}`;
}

/** The choices with their names. A value set by hand that is not among them is added. */
export function policyChoices(current: string): [string, string][] {
  const choices = Object.entries(policyNames);
  if (policyNames[current] === undefined) {
    choices.push([current, policyName(current)]);
  }

  return choices;
}

/** As `df` counts: space that only root may use is not available. From 0 to 1. */
export function usedShare(space: Space): number {
  const usable = space.used + space.available;
  if (usable === 0) {
    return 0;
  }

  return space.used / usable;
}

export function badSectors(reading: Reading): number {
  return (reading.reallocated_sectors ?? 0) + (reading.pending_sectors ?? 0);
}

export type HealthState = 'failing' | 'bad_sectors' | 'silent' | 'healthy' | 'unsupported' | 'unread';

export function healthState(disk: Disk): HealthState {
  const { reading, failed_reads: failedReads } = disk.health;
  if (reading === null) {
    return 'unread';
  }
  if (reading.verdict === 'failing') {
    return 'failing';
  }
  if (reading.verdict === 'unsupported') {
    return 'unsupported';
  }
  if (badSectors(reading) > 0) {
    return 'bad_sectors';
  }

  if (failedReads > 0) {
    return 'silent';
  }

  return 'healthy';
}

export function diskTitle(disk: Disk): string {
  return disk.model ?? 'Unknown model';
}

/** The page title: the worst thing first. */
export function describeStorage(overview: Overview | null): string {
  if (overview === null) {
    return 'Storage';
  }

  const states = overview.disks.map(healthState);
  const failing = states.filter((state) => state === 'failing').length;
  if (failing > 0) {
    return `${countOf(failing, 'disk is', 'disks are')} failing`;
  }
  const lostPool = overview.pools.find((pool) => pool.is_missing);
  if (lostPool !== undefined) {
    return `The pool ${lostPool.mount_point} is not mounted`;
  }
  const lostMembers = new Set(
    overview.pools
      .filter((pool) => pool.is_mounted)
      .flatMap((pool) => pool.members)
      .filter((member) => !member.is_mounted)
      .map((member) => member.path),
  );
  if (lostMembers.size > 0) {
    return `${countOf(lostMembers.size, 'pool member is', 'pool members are')} not mounted`;
  }
  const incompleteRaid = overview.degraded_raids[0];
  if (incompleteRaid !== undefined) {
    return `The RAID ${incompleteRaid.name} is not complete`;
  }
  const worn = states.filter((state) => state === 'bad_sectors').length;
  if (worn > 0) {
    return `${countOf(worn, 'disk has', 'disks have')} bad sectors`;
  }
  const silent = states.filter((state) => state === 'silent').length;
  if (silent > 0) {
    return `${countOf(silent, 'disk', 'disks')} did not answer`;
  }
  if (!states.includes('healthy')) {
    return 'No disk has reported its health';
  }

  return 'No disk reports a problem';
}

/** The first free name of the form disk1, disk2 and so on. */
export function suggestName(overview: Overview): string {
  const taken = new Set(
    [
      ...overview.filesystems.map((filesystem) => filesystem.mount_point),
      ...overview.pools.flatMap((pool) => pool.members.map((member) => member.path)),
    ].map((path) => path.slice(path.lastIndexOf('/') + 1)),
  );
  let number = 1;
  while (taken.has(`disk${String(number)}`)) {
    number += 1;
  }

  return `disk${String(number)}`;
}
