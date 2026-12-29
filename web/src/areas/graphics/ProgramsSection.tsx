import { AppWindow } from 'lucide-react';
import type { ReactNode } from 'react';

import { EmptyState } from '../../components/EmptyState';
import { valueText } from '../../components/Timeline';
import { Section } from '../../components/Section';
import { Table, TableCell, TableHead, TableRow } from '../../components/ui/table';
import { formatSmallMemory } from '../overview/readings';
import type { Program } from './api';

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
                <TableCell>{valueText(program.memory_bytes, formatSmallMemory)}</TableCell>
              </TableRow>
            ))}
          </tbody>
        </Table>
      )}
    </Section>
  );
}
