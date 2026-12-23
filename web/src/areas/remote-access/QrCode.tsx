import type { ReactNode } from 'react';
import { encode } from 'uqr';

/** Scanners need this many light squares around the code. */
const QUIET_ZONE = 4;

/** Drawn here in the page, so that the text goes nowhere else. */
export function QrCode({ text, label }: { text: string; label: string }): ReactNode {
  const { data, size } = encode(text, { ecc: 'M', border: QUIET_ZONE });
  const squares = data.flatMap((row, y) =>
    row.flatMap((isDark, x) => {
      if (!isDark) {
        return [];
      }
      return [`M${String(x)} ${String(y)}h1v1h-1z`];
    }),
  );

  return (
    <svg
      className="w-full max-w-80 self-center rounded-lg"
      role="img"
      aria-label={label}
      viewBox={`0 0 ${String(size)} ${String(size)}`}
      shapeRendering="crispEdges"
    >
      <rect width="100%" height="100%" fill="#ffffff" />
      <path d={squares.join('')} fill="#000000" />
    </svg>
  );
}
