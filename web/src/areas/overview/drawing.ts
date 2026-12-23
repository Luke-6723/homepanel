import type { History, Reading } from '../../lib/metrics';

export const WIDTH = 1000;
export const HEIGHT = 100;

interface Position {
  x: string;
  y: string;
}

export function toX(at: number, history: History): number {
  return ((at - history.from) / (history.to - history.from)) * WIDTH;
}

/** One list for every stretch without missing readings, for example while the server was off. */
function stretches(history: History, reading: Reading, top: number): Position[][] {
  const found: Position[][] = [];
  let previousAt = -Infinity;
  for (const point of history.points) {
    const value = point[reading];
    if (value === null) {
      continue;
    }
    if (point.at - previousAt > history.seconds_per_point) {
      found.push([]);
    }
    found.at(-1)?.push({
      x: toX(point.at, history).toFixed(1),
      y: (HEIGHT - (value / top) * HEIGHT).toFixed(1),
    });
    previousAt = point.at;
  }

  return found;
}

function connect(positions: Position[]): string {
  return positions.map(({ x, y }) => `${x} ${y}`).join('L');
}

export function drawLine(history: History, reading: Reading, top: number): string {
  return stretches(history, reading, top)
    .map((positions) => `M${connect(positions)}h0`)
    .join('');
}

/** The space between the line and the bottom. */
export function drawArea(history: History, reading: Reading, top: number): string {
  return stretches(history, reading, top)
    .map((positions) => {
      const first = positions[0]?.x ?? '0';
      const last = positions.at(-1)?.x ?? '0';
      return `M${first} ${String(HEIGHT)}L${connect(positions)}L${last} ${String(HEIGHT)}Z`;
    })
    .join('');
}
