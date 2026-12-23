import { ClipboardPaste, Copy, X } from 'lucide-react';
import { useCallback, useEffect, useRef, useState } from 'react';
import type { ReactNode } from 'react';

import { ErrorNotice } from '../../components/ErrorNotice';
import { PageTitle } from '../../components/PageTitle';
import { Button } from '../../components/ui/button';
import { ApiError, toApiError } from '../../lib/api';
import { KeyBar } from './KeyBar';
import { TerminalConnection } from './connection';
import type { State, Status } from './connection';
import { createScreen } from './screen';
import type { TerminalScreen } from './screen';
import { useVisibleHeight } from './useVisibleHeight';

const titles: Record<Status, string> = {
  connecting: 'Opening a terminal',
  connected: 'Terminal is open',
  reconnecting: 'Connection lost, trying again',
  ended: 'The shell has ended',
  taken: 'Open on another page',
  gone: 'The terminal was closed',
  failed: 'No terminal is open',
};

const explanations: Partial<Record<Status, string>> = {
  reconnecting: 'The shell keeps running for 5 minutes while the connection is lost.',
  ended: 'Open a new terminal to continue.',
  taken: 'This terminal is now used on another page of this browser.',
  gone: 'It was away for more than 5 minutes, or homepanel was restarted.',
};

const clipboardError = new ApiError(
  'clipboard',
  'The browser did not allow this page to use the clipboard.',
);

interface Parts {
  screen: TerminalScreen;
  connection: TerminalConnection;
}

/** Keeps the place of the buttons that appear once the terminal is open. */
function ButtonSpace(): ReactNode {
  return (
    <div className="contents *:invisible">
      <Button size="sm">
        <Copy />
        Copy
      </Button>
      <Button size="sm">
        <ClipboardPaste />
        Paste
      </Button>
      <Button size="sm">
        <X />
        Close terminal
      </Button>
    </div>
  );
}

export function TerminalPage(): ReactNode {
  const host = useRef<HTMLDivElement>(null);
  const area = useRef<HTMLElement>(null);
  const firstButton = useRef<HTMLButtonElement>(null);
  const [parts, setParts] = useState<Parts | null>(null);
  const [state, setState] = useState<State>({ status: 'connecting', error: null });
  const [problem, setProblem] = useState<ApiError | null>(null);
  const [message, setMessage] = useState('');
  const [isControlHeld, setIsControlHeld] = useState(false);
  const { status, error } = state;
  const isUsable = status === 'connected' || status === 'reconnecting';

  useVisibleHeight(area);

  const copy = useCallback((screen: TerminalScreen): void => {
    setProblem(null);
    navigator.clipboard.writeText(screen.text()).then(
      () => {
        setMessage('Copied');
        screen.focus();
      },
      () => {
        setProblem(clipboardError);
      },
    );
  }, []);

  useEffect(() => {
    if (host.current === null) {
      return undefined;
    }

    const screen = createScreen(host.current, {
      onInput: (text) => {
        connection.input(text);
      },
      onResize: (size) => {
        connection.resize(size);
      },
      onUsed: () => {
        connection.markUsed();
      },
      onLeave: () => {
        firstButton.current?.focus();
      },
      onCopy: () => {
        copy(screen);
      },
      onControlUsed: () => {
        setIsControlHeld(false);
      },
    });
    const connection = new TerminalConnection(screen, setState);
    connection.start();
    setParts({ screen, connection });

    return () => {
      connection.stop();
      screen.remove();
    };
  }, [copy]);

  useEffect(() => {
    if (status === 'connected') {
      parts?.screen.focus();
    }
  }, [status, parts]);

  const paste = (screen: TerminalScreen): void => {
    setProblem(null);
    navigator.clipboard.readText().then(
      (text) => {
        setMessage('Pasted');
        screen.paste(text);
        screen.focus();
      },
      () => {
        setProblem(clipboardError);
      },
    );
  };

  const close = (): void => {
    setProblem(null);
    parts?.connection.close().catch((reason: unknown) => {
      setProblem(toApiError(reason));
    });
  };

  const open = (): void => {
    setMessage('');
    parts?.connection.open();
  };

  const toggleControl = (): void => {
    parts?.screen.setControl(!isControlHeld);
    setIsControlHeld(!isControlHeld);
  };

  return (
    <>
      <PageTitle area="Terminal">{titles[status]}</PageTitle>
      {explanations[status] !== undefined && <p role="status">{explanations[status]}</p>}
      {error !== null && <ErrorNotice error={error} />}
      {problem !== null && <ErrorNotice error={problem} />}
      <section className="terminal-area" aria-label="Terminal" ref={area}>
        <div className="terminal-actions flex flex-wrap items-center gap-2">
          {status === 'taken' && (
            <Button
              size="sm"
              variant="default"
              onClick={() => {
                parts?.connection.resume();
              }}
            >
              Use it here
            </Button>
          )}
          {!isUsable && status !== 'connecting' && (
            <Button size="sm" ref={firstButton} onClick={open}>
              Open a new terminal
            </Button>
          )}
          {status === 'connecting' && <ButtonSpace />}
          {isUsable && parts !== null && (
            <>
              <Button
                size="sm"
                ref={firstButton}
                onClick={() => {
                  copy(parts.screen);
                }}
              >
                <Copy />
                Copy
              </Button>
              <Button
                size="sm"
                onClick={() => {
                  paste(parts.screen);
                }}
              >
                <ClipboardPaste />
                Paste
              </Button>
              <Button size="sm" onClick={close}>
                <X />
                Close terminal
              </Button>
            </>
          )}
          <label className="choice">
            <input
              type="checkbox"
              onChange={(event) => {
                parts?.screen.setScreenReader(event.target.checked);
              }}
            />
            Screen reader mode
          </label>
          <span role="status" className="text-sm text-muted-foreground">
            {message}
          </span>
        </div>
        <div className="terminal-screen" ref={host} />
        <KeyBar
          screen={parts?.screen ?? null}
          isControlHeld={isControlHeld}
          onControl={toggleControl}
        />
        <p className="terminal-hint text-sm text-muted-foreground">
          Ctrl+Shift+C copies, Ctrl+Shift+V pastes. Ctrl+Shift+Up leaves the terminal with the
          keyboard. Without a selection, Copy takes the whole screen.
        </p>
      </section>
    </>
  );
}
