import '@xterm/xterm/css/xterm.css';

import { FitAddon } from '@xterm/addon-fit';
import { Terminal } from '@xterm/xterm';
import type { ITheme } from '@xterm/xterm';

import { allowTerminalStyles } from './allowedStyles';
import type { Size } from './api';
import type { Screen } from './connection';

const CONTROL_MASK = 0x1f;
const READABLE_CONTRAST = 4.5;

export type ArrowKey = 'A' | 'B' | 'C' | 'D';

export interface ScreenHandlers {
  onInput: (text: string) => void;
  onResize: (size: Size) => void;
  /** The user typed or pasted, unlike `onInput`, which also has automatic answers. */
  onUsed: () => void;
  /** The user asked to leave the terminal with the keyboard. */
  onLeave: () => void;
  onCopy: () => void;
  /** The Ctrl key of the key bar was used up by the next key. */
  onControlUsed: () => void;
}

export interface TerminalScreen extends Screen {
  focus: () => void;
  paste: (text: string) => void;
  /** Types a key that a phone does not have. */
  press: (text: string) => void;
  pressArrow: (key: ArrowKey) => void;
  setControl: (isHeld: boolean) => void;
  setScreenReader: (isOn: boolean) => void;
  /** The selected text, or everything on the screen if nothing is selected. */
  text: () => string;
  remove: () => void;
}

function readTheme(): ITheme {
  const styles = getComputedStyle(document.documentElement);
  const color = (name: string): string => styles.getPropertyValue(name).trim();

  return {
    background: color('--page'),
    foreground: color('--text'),
    cursor: color('--focus'),
    cursorAccent: color('--page'),
    selectionBackground: color('--primary'),
    selectionForeground: '#ffffff',
    selectionInactiveBackground: color('--usage-track'),
  };
}

export function createScreen(host: HTMLElement, handlers: ScreenHandlers): TerminalScreen {
  const removeStyles = allowTerminalStyles();
  const terminal = new Terminal({
    cursorBlink: !window.matchMedia('(prefers-reduced-motion: reduce)').matches,
    fontFamily: "ui-monospace, 'Cascadia Mono', Menlo, Consolas, 'DejaVu Sans Mono', monospace",
    fontSize: 14,
    minimumContrastRatio: READABLE_CONTRAST,
    scrollback: 5000,
    theme: readTheme(),
  });
  const fit = new FitAddon();
  let isControlHeld = false;

  terminal.loadAddon(fit);
  terminal.open(host);
  fit.fit();

  terminal.onData((text) => {
    if (!isControlHeld || text.length !== 1) {
      handlers.onInput(text);
      return;
    }
    isControlHeld = false;
    handlers.onControlUsed();
    handlers.onInput(String.fromCharCode(text.toUpperCase().charCodeAt(0) & CONTROL_MASK));
  });
  terminal.onBinary(handlers.onInput);
  terminal.onResize(({ cols, rows }) => {
    handlers.onResize({ columns: cols, rows });
  });
  terminal.attachCustomKeyEventHandler((event) => {
    const isShortcut = event.type === 'keydown' && event.ctrlKey && event.shiftKey;
    if (isShortcut && event.code === 'KeyC') {
      event.preventDefault();
      handlers.onCopy();
      return false;
    }
    if (isShortcut && event.code === 'ArrowUp') {
      event.preventDefault();
      handlers.onLeave();
      return false;
    }
    return true;
  });

  const uses = ['keydown', 'beforeinput', 'paste'];
  for (const use of uses) {
    host.addEventListener(use, handlers.onUsed, { capture: true });
  }
  const resizes = new ResizeObserver(() => {
    fit.fit();
  });
  resizes.observe(host);
  const themes = new MutationObserver(() => {
    terminal.options.theme = readTheme();
  });
  themes.observe(document.documentElement, { attributeFilter: ['data-theme'] });

  const press = (text: string): void => {
    handlers.onUsed();
    terminal.input(text);
  };

  return {
    size: () => ({ columns: terminal.cols, rows: terminal.rows }),
    reset: () => {
      terminal.reset();
    },
    write: (bytes, onShown) => {
      terminal.write(bytes, onShown);
    },
    focus: () => {
      terminal.focus();
    },
    paste: (text) => {
      handlers.onUsed();
      terminal.paste(text);
    },
    press,
    pressArrow: (key) => {
      let prefix = '\x1b[';
      if (terminal.modes.applicationCursorKeysMode) {
        prefix = '\x1bO';
      }
      press(`${prefix}${key}`);
    },
    setControl: (isHeld) => {
      isControlHeld = isHeld;
    },
    setScreenReader: (isOn) => {
      terminal.options.screenReaderMode = isOn;
    },
    text: () => terminal.getSelection() || readVisibleText(terminal),
    remove: () => {
      themes.disconnect();
      resizes.disconnect();
      terminal.dispose();
      removeStyles();
      for (const use of uses) {
        host.removeEventListener(use, handlers.onUsed, { capture: true });
      }
    },
  };
}

function readVisibleText(terminal: Terminal): string {
  const buffer = terminal.buffer.active;
  let text = '';

  for (let row = 0; row < terminal.rows; row += 1) {
    const line = buffer.getLine(buffer.viewportY + row);
    if (line === undefined) {
      break;
    }
    if (row > 0 && !line.isWrapped) {
      text += '\n';
    }
    text += line.translateToString(true);
  }

  return text.trimEnd();
}
