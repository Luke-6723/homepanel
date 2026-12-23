import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter, Route, Routes } from 'react-router';
import { expect, test } from 'vitest';

import type { Disk, Overview, Pool, Preparation } from '../../web/src/areas/storage/api';
import { describeStorage, suggestName, usedShare } from '../../web/src/areas/storage/describe';
import { StoragePage } from '../../web/src/areas/storage/StoragePage';
import { fakeServer, json, refusal } from './fakeServer';
import { pageStatus } from './pageStatus';

const space = { size: 1000, used: 400, available: 600 };

const usedDisk: Disk = {
  name: 'sda',
  model: 'Example Disk',
  serial: 'SERIAL1',
  size: 1000,
  is_rotational: true,
  contents: [
    { name: 'sda1', size: 1000, filesystem: 'ext4', label: null, mount_point: '/mnt/disk1' },
  ],
  refusal: 'sda1 is mounted at /mnt/disk1.',
  health: {
    is_asleep: false,
    failed_reads: 0,
    are_sectors_acknowledged: false,
    reading: {
      at: 1_700_000_000,
      verdict: 'passed',
      celsius: 41,
      power_on_hours: 1234,
      reallocated_sectors: 0,
      pending_sectors: 0,
    },
  },
};

const newDisk: Disk = {
  ...usedDisk,
  name: 'sdb',
  serial: 'SERIAL2',
  contents: [{ name: 'sdb1', size: 500, filesystem: 'ntfs', label: 'old', mount_point: null }],
  refusal: null,
  health: { is_asleep: true, failed_reads: 0, are_sectors_acknowledged: false, reading: null },
};

const pool: Pool = {
  mount_point: '/mnt/pool',
  is_mounted: true,
  is_missing: false,
  space,
  members: [
    { path: '/mnt/disk1', disk: 'sda', is_mounted: true, space },
    { path: '/mnt/disk2', disk: null, is_mounted: false, space: null },
  ],
  create_policy: 'mfs',
  minimum_free_bytes: 20 * 2 ** 30,
  has_redundancy: false,
  is_degraded: false,
  is_missing_redundancy_acknowledged: false,
  read_only_reason: null,
};

const overview: Overview = {
  disks: [usedDisk, newDisk],
  filesystems: [
    {
      mount_point: '/mnt/disk1',
      device: 'sda1',
      disk: 'sda',
      kind: 'ext4',
      space,
      can_join_pool: false,
    },
  ],
  pools: [pool],
  degraded_raids: [],
  preparation: null,
  can_read_health: true,
};

function open(path = '/storage'): void {
  render(
    <MemoryRouter initialEntries={[path]}>
      <Routes>
        <Route path="storage/*" element={<StoragePage />} />
      </Routes>
    </MemoryRouter>,
  );
}

const done = (): Response => new Response(null, { status: 204 });

test('disks and pools are shown with their state in words', async () => {
  const user = userEvent.setup();
  fakeServer({ 'GET /api/storage': () => json(overview) });
  open('/storage/disks');

  expect(await screen.findByText('Healthy')).toBeTruthy();
  expect(pageStatus()).toBe('1 pool member is not mounted');
  expect(screen.getByText('41 °C')).toBeTruthy();
  expect(screen.getByText('Asleep')).toBeTruthy();
  expect(screen.getByText('Not read yet')).toBeTruthy();

  await user.click(screen.getByRole('link', { name: 'Pool' }));
  expect(screen.getByText('No redundancy')).toBeTruthy();
  expect(screen.getByText('Not mounted')).toBeTruthy();
});

test('only a disk that is not refused can be prepared, with its serial number', async () => {
  const user = userEvent.setup();
  const requests: unknown[] = [];
  fakeServer({
    'GET /api/storage': () => json(overview),
    'POST /api/storage/prepare': (body) => {
      requests.push(body);
      return done();
    },
  });
  open('/storage/disks');
  await screen.findByText(/Cannot be erased. sda1 is mounted/);
  expect(screen.queryByRole('button', { name: 'Prepare sda' })).toBeNull();
  const prepare = screen.getByRole('button', { name: 'Prepare sdb' });
  expect(prepare.textContent).toBe('Prepare');
  await user.click(prepare);

  const dialog = within(screen.getByRole('dialog'));
  expect(dialog.getByText(/ntfs, named old/)).toBeTruthy();
  await user.click(dialog.getByRole('button', { name: 'Erase disk' }));
  expect(requests).toEqual([]);
  await user.type(dialog.getByLabelText(/to confirm/), 'SERIAL2');
  await user.click(dialog.getByRole('button', { name: 'Erase disk' }));

  expect(requests).toEqual([
    { disk: 'sdb', typed_serial: 'SERIAL2', name: 'disk3', pool: '/mnt/pool' },
  ]);
});

test('pool settings send only what changed', async () => {
  const user = userEvent.setup();
  const requests: unknown[] = [];
  fakeServer({
    'GET /api/storage': () => json(overview),
    'POST /api/storage/pool': (body) => {
      requests.push(body);
      return done();
    },
  });
  open();

  await user.click(await screen.findByRole('button', { name: 'Settings' }));
  const minimum = screen.getByLabelText(/Minimum free space/);
  await user.clear(minimum);
  await user.type(minimum, '1.5');
  await user.click(screen.getByRole('button', { name: 'Save' }));

  await waitFor(() => {
    expect(screen.queryByRole('dialog')).toBeNull();
  });
  expect(requests).toEqual([
    { pool: '/mnt/pool', change: { minimum_free_bytes: 1.5 * 2 ** 30 } },
  ]);
});

test('removing a member says that its files are kept', async () => {
  const user = userEvent.setup();
  const calls = fakeServer({
    'GET /api/storage': () => json(overview),
    'POST /api/storage/pool/remove': () => refusal(422, 'invalid_input', 'This is the last one.'),
  });
  open();

  await user.click(await screen.findByRole('button', { name: 'Actions for /mnt/disk1' }));
  await user.click(await screen.findByRole('menuitem', { name: 'Remove from pool' }));
  const dialog = within(await screen.findByRole('dialog'));
  expect(dialog.getByText(/Nothing is deleted/)).toBeTruthy();
  await user.click(dialog.getByRole('button', { name: 'Remove from pool' }));

  expect((await dialog.findByRole('alert')).textContent).toContain('This is the last one.');
  expect(calls).toContain('POST /api/storage/pool/remove');
});

test('missing redundancy can be acknowledged and stays visible', async () => {
  const user = userEvent.setup();
  let isAcknowledged = false;
  fakeServer({
    'GET /api/storage': () =>
      json({
        ...overview,
        pools: [{ ...pool, is_missing_redundancy_acknowledged: isAcknowledged }],
      }),
    'POST /api/storage/acknowledge': (body) => {
      expect(body).toEqual({ fact: 'no_redundancy', pool: '/mnt/pool', is_acknowledged: true });
      isAcknowledged = true;
      return done();
    },
  });
  open();

  await user.click(await screen.findByRole('button', { name: /Stop listing it/ }));

  expect(await screen.findByRole('button', { name: /List it as a problem again/ })).toBeTruthy();
  expect(screen.getByText('No redundancy')).toBeTruthy();
});

test('a server without pools or disks still has a page', async () => {
  const user = userEvent.setup();
  fakeServer({
    'GET /api/storage': () =>
      json({ ...overview, disks: [], filesystems: [], pools: [], can_read_health: false }),
  });
  open();

  expect(await screen.findByText(/no mergerfs pool/)).toBeTruthy();
  await user.click(screen.getByRole('link', { name: 'Disks 0' }));
  expect(screen.getByText(/no disks that homepanel can see/)).toBeTruthy();
  expect(screen.getByText(/is not installed/)).toBeTruthy();
});

test('used space counts as df does, and names do not repeat', () => {
  expect(usedShare({ size: 100, used: 45, available: 45 })).toBe(0.5);
  expect(usedShare({ size: 0, used: 0, available: 0 })).toBe(0);
  expect(suggestName(overview)).toBe('disk3');
});

test('the title names what is missing before what is worn', () => {
  const mounted = pool.members.slice(0, 1);
  const healthy: Overview = { ...overview, pools: [{ ...pool, members: mounted }] };
  const lost = { ...pool, is_mounted: false, is_missing: true };
  const silentDisk: Disk = { ...usedDisk, health: { ...usedDisk.health, failed_reads: 1 } };

  expect(describeStorage(healthy)).toBe('No disk reports a problem');
  expect(describeStorage(overview)).toBe('1 pool member is not mounted');
  expect(describeStorage({ ...overview, pools: [lost] })).toBe('The pool /mnt/pool is not mounted');
  // A pool with "noauto" in fstab may be off.
  expect(describeStorage({ ...overview, pools: [{ ...lost, is_missing: false }] })).toBe(
    'No disk reports a problem',
  );
  expect(
    describeStorage({
      ...healthy,
      degraded_raids: [{ name: 'md0', level: 'raid1', missing_disks: 1 }],
    }),
  ).toBe('The RAID md0 is not complete');
  expect(describeStorage({ ...healthy, disks: [silentDisk] })).toBe('1 disk did not answer');
});

test('a disk that stopped answering is not called healthy', async () => {
  const silentDisk: Disk = { ...usedDisk, health: { ...usedDisk.health, failed_reads: 1 } };
  fakeServer({ 'GET /api/storage': () => json({ ...overview, disks: [silentDisk] }) });
  open('/storage/disks');

  expect(await screen.findByText('Did not answer')).toBeTruthy();
  expect(screen.getByText(/Last read/)).toBeTruthy();
  expect(screen.queryByText('Healthy')).toBeNull();
});

test('a RAID that lacks a disk is not called safe', async () => {
  fakeServer({
    'GET /api/storage': () =>
      json({
        ...overview,
        pools: [{ ...pool, is_degraded: true }],
        degraded_raids: [{ name: 'md0', level: 'raid1', missing_disks: 1 }],
      }),
  });
  open();

  expect(await screen.findByText('RAID not complete')).toBeTruthy();
  expect(screen.getByRole('alert').textContent).toContain('md0 (raid1): 1 missing');
  expect(screen.queryByText(/survives the loss/)).toBeNull();
  expect(screen.queryByRole('button', { name: /Stop listing it/ })).toBeNull();
});

test('a preparation that the agent did not finish is shown as interrupted', async () => {
  const preparation: Preparation = {
    disk: 'sdb',
    serial: 'SERIAL2',
    mount_point: '/mnt/disk3',
    pool: null,
    step: 'format',
    is_finished: true,
    error: 'The agent stopped.',
    is_interrupted: true,
  };
  fakeServer({ 'GET /api/storage': () => json({ ...overview, preparation }) });
  open();

  const notice = await screen.findByRole('alert');
  expect(notice.textContent).toContain('Preparing sdb was interrupted');
  expect(notice.textContent).toContain('What was on the disk is lost.');
});
