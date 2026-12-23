import { useEffect } from 'react';
import type { RefObject } from 'react';

/** A phone's keyboard covers part of the page. Below this share it must be open. */
const KEYBOARD_SHARE = 0.75;

/** Fits the element into the part of the page that a phone's keyboard leaves free. */
export function useVisibleHeight(element: RefObject<HTMLElement | null>): void {
  useEffect(() => {
    const viewport = window.visualViewport;
    if (viewport === null) {
      return undefined;
    }

    const update = (): void => {
      const area = element.current;
      if (area === null) {
        return;
      }
      const isKeyboardOpen = viewport.height < window.innerHeight * KEYBOARD_SHARE;
      area.style.setProperty('--visible-height', `${String(viewport.height)}px`);
      area.classList.toggle('with-keyboard', isKeyboardOpen);
      if (isKeyboardOpen) {
        area.scrollIntoView({ block: 'start' });
      }
    };
    update();
    viewport.addEventListener('resize', update);

    return () => {
      viewport.removeEventListener('resize', update);
    };
  }, [element]);
}
