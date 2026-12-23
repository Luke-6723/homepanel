import { useCallback } from 'react';
import type { RefCallback } from 'react';
import { useLocation } from 'react-router';
import { z } from 'zod';

const heightSchema = z.object({ window_width: z.number(), height: z.number() });

function read(key: string): number | null {
  try {
    const saved = heightSchema.parse(JSON.parse(sessionStorage.getItem(key) ?? 'null'));
    if (saved.window_width === window.innerWidth) {
      return saved.height;
    }
  } catch {
    // Nothing is known yet. The placeholder then has a height of its own.
  }

  return null;
}

interface RememberedHeight {
  height: number | null;
  /** For the element whose height is remembered. */
  measure: RefCallback<HTMLElement>;
}

/**
 * Remembers how high a part of the page was, until the tab closes. Its placeholder can then
 * take the same space, so that nothing moves when the data arrives.
 */
export function useRememberedHeight(name: string): RememberedHeight {
  const { pathname } = useLocation();
  const key = `homepanel-height ${pathname} ${name}`;

  const measure = useCallback(
    (element: HTMLElement | null) => {
      if (element === null) {
        return undefined;
      }
      const observer = new ResizeObserver(() => {
        const { height } = element.getBoundingClientRect();
        sessionStorage.setItem(key, JSON.stringify({ window_width: window.innerWidth, height }));
      });
      observer.observe(element);

      return () => {
        observer.disconnect();
      };
    },
    [key],
  );

  return { height: read(key), measure };
}
