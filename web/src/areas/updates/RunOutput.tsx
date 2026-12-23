import { useLayoutEffect, useRef } from 'react';
import type { ReactNode } from 'react';

import type { Run } from './api';

const NEAR_END_PX = 40;

/** What the installation prints. Follows the end unless the user scrolled up. */
export function RunOutput({ run }: { run: Run }): ReactNode {
  const box = useRef<HTMLPreElement>(null);
  const isAtEnd = useRef(true);

  useLayoutEffect(() => {
    if (box.current !== null && isAtEnd.current) {
      box.current.scrollTop = box.current.scrollHeight;
    }
  }, [run.output]);

  const rememberPosition = (): void => {
    if (box.current === null) {
      return;
    }
    const { scrollHeight, scrollTop, clientHeight } = box.current;
    isAtEnd.current = scrollHeight - scrollTop - clientHeight < NEAR_END_PX;
  };

  if (run.output === '') {
    return <p className="text-sm text-muted-foreground">There is no output yet.</p>;
  }

  return (
    <pre ref={box} className="max-h-105 rounded-lg border bg-muted p-3.5" onScroll={rememberPosition}>
      {run.output}
    </pre>
  );
}
