import { useLayoutEffect, useRef } from 'react';
import type { ReactNode } from 'react';

interface OutputBoxProps {
  label: string;
  text: string;
}

const END_TOLERANCE_PX = 8;

/**
 * Text that grows at the end, and stays there unless the user scrolls up. A read-only
 * text field, because it can be scrolled and copied with the keyboard everywhere.
 */
export function OutputBox({ label, text }: OutputBoxProps): ReactNode {
  const box = useRef<HTMLTextAreaElement>(null);
  const isAtEnd = useRef(true);

  useLayoutEffect(() => {
    if (box.current !== null && isAtEnd.current) {
      box.current.scrollTop = box.current.scrollHeight;
    }
  }, [text]);

  return (
    <textarea
      ref={box}
      className="h-80 w-full resize-y py-2.5 font-mono text-[13px] leading-normal"
      aria-label={label}
      readOnly
      spellCheck={false}
      value={text}
      onScroll={(event) => {
        const { scrollTop, scrollHeight, clientHeight } = event.currentTarget;
        isAtEnd.current = scrollHeight - scrollTop - clientHeight < END_TOLERANCE_PX;
      }}
    />
  );
}
