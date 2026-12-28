import { AppWindow } from 'lucide-react';
import type { ReactNode } from 'react';

import { EmptyState } from '../../components/EmptyState';
import { valueText } from '../../components/Timeline';
import { Section } from '../../components/Section';
import { Table, TableCell, TableHead, TableRow } from '../../components/ui/table';
import { formatMemory } from '../overview/readings';
import type { Program } from './api';

const BYTES_PER_MIB = 1024 ** 2;
const MIB_PER_GIB = 1024;

/** Most programs use less than one GiB. */
function formatUse(bytes: number): string {
  const mebibytes = bytes / BYTES_PER_MIB;
  if (mebibytes < MIB_PER_GIB) {
    return `${mebibytes.toFixed(0)} MiB`;
  }

  return formatMemory(bytes);
}

function workText({ work }: Program): string {
  if (work.length > 1) {
    return 'Graphics and compute';
  }
  if (work[0] === 'compute') {
    return 'Compute';
  }

  return 'Graphics';
}

export function ProgramsSection({ programs }: { programs: Program[] }): ReactNode {
  return (
    <Section title="Using the card">
      {programs.length === 0 && <EmptyState Icon={AppWindow}>No program uses the card now.</EmptyState>}
      {programs.length > 0 && (
        <Table>
          <caption className="visually-hidden">Programs that use the graphics card</caption>
          <thead>
            <tr>
              <TableHead>Program</TableHead>
              <TableHead>Kind of work</TableHead>
              <TableHead>Memory</TableHead>
            </tr>
          </thead>
          <tbody>
            {programs.map((program) => (
              <TableRow key={program.name}>
                <TableCell>{program.name}</TableCell>
                <TableCell>{workText(program)}</TableCell>
                <TableCell>{valueText(program.memory_bytes, formatUse)}</TableCell>
              </TableRow>
            ))}
          </tbody>
        </Table>
      )}
    </Section>
  );
}
