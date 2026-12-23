import type { PointerEvent, ReactNode } from 'react';

import type { ArrowKey, TerminalScreen } from './screen';
import { Button } from '../../components/ui/button';

interface KeyBarProps {
  screen: TerminalScreen | null;
  isControlHeld: boolean;
  onControl: () => void;
}

const keys = [
  { name: 'Esc', text: '\x1b' },
  { name: 'Tab', text: '\t' },
];

const arrows: { name: string; symbol: string; key: ArrowKey }[] = [
  { name: 'Left', symbol: '←', key: 'D' },
  { name: 'Down', symbol: '↓', key: 'B' },
  { name: 'Up', symbol: '↑', key: 'A' },
  { name: 'Right', symbol: '→', key: 'C' },
];

/** Without this, a tap would take the focus and close the phone's keyboard. */
function keepFocus(event: PointerEvent): void {
  event.preventDefault();
}

/** Keys that a phone's keyboard does not have. */
export function KeyBar({ screen, isControlHeld, onControl }: KeyBarProps): ReactNode {
  return (
    <div className="terminal-keys" role="toolbar" aria-label="Terminal keys">
      {keys.map(({ name, text }) => (
        <Button
          key={name}
          onPointerDown={keepFocus}
          onClick={() => {
            screen?.press(text);
          }}
        >
          {name}
        </Button>
      ))}
      <Button
        aria-pressed={isControlHeld}
        onPointerDown={keepFocus}
        onClick={onControl}
      >
        Ctrl
      </Button>
      {arrows.map(({ name, symbol, key }) => (
        <Button
          key={name}
          aria-label={name}
          onPointerDown={keepFocus}
          onClick={() => {
            screen?.pressArrow(key);
          }}
        >
          {symbol}
        </Button>
      ))}
    </div>
  );
}
