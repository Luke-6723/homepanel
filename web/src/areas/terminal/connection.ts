import { fetchSession, toApiError } from '../../lib/api';
import type { ApiError } from '../../lib/api';
import { closeTerminal, eventSchema, openTerminal, terminalUrl } from './api';
import type { Control, Size, TerminalEvent } from './api';

const STORAGE_KEY = 'homepanel-terminal';
const RETRY_DELAY_MS = 2000;
const USED_INTERVAL_MS = 30_000;
/** The agent refuses larger messages. */
const MAX_INPUT_BYTES = 16 * 1024;

export type Status =
  | 'connecting'
  | 'connected'
  | 'reconnecting'
  | 'ended'
  | 'taken'
  | 'gone'
  | 'failed';

export interface State {
  status: Status;
  error: ApiError | null;
}

export interface Screen {
  size: () => Size;
  reset: () => void;
  write: (bytes: Uint8Array, onShown: () => void) => void;
}

/**
 * Keeps one terminal of the server connected to the screen. The browser tab remembers
 * which one, so that a reload or a visit to another page returns to it.
 */
export class TerminalConnection {
  private readonly screen: Screen;
  private readonly onChange: (state: State) => void;
  private readonly encoder = new TextEncoder();
  private id: string | null = null;
  private socket: WebSocket | null = null;
  private retry: ReturnType<typeof setTimeout> | undefined;
  private isStopped = false;
  private isRestored = false;
  private isNew = false;
  private replayBytes = 0;
  private usedAt = -USED_INTERVAL_MS;

  constructor(screen: Screen, onChange: (state: State) => void) {
    this.screen = screen;
    this.onChange = onChange;
  }

  start(): void {
    const remembered = sessionStorage.getItem(STORAGE_KEY);
    if (remembered === null) {
      this.open();
      return;
    }

    this.isRestored = true;
    this.id = remembered;
    this.show('connecting');
    this.connect(remembered);
  }

  /** Starts a new shell in place of the current one. */
  open(): void {
    this.disconnect();
    this.forget();
    this.screen.reset();
    this.show('connecting');

    openTerminal(this.screen.size()).then(
      (id) => {
        if (this.isStopped) {
          closeTerminal(id).catch(() => undefined);
          return;
        }
        sessionStorage.setItem(STORAGE_KEY, id);
        this.id = id;
        this.isNew = true;
        this.connect(id);
      },
      (reason: unknown) => {
        this.show('failed', toApiError(reason));
      },
    );
  }

  /** Takes the terminal back from another page. */
  resume(): void {
    if (this.id !== null) {
      this.show('connecting');
      this.connect(this.id);
    }
  }

  async close(): Promise<void> {
    if (this.id !== null) {
      await closeTerminal(this.id);
    }
  }

  /** Leaves the shell running for a while, so that the user can come back to it. */
  stop(): void {
    this.isStopped = true;
    this.disconnect();
  }

  input(text: string): void {
    // While old output is shown again, the screen also answers old questions in it.
    if (this.replayBytes > 0) {
      return;
    }

    const bytes = this.encoder.encode(text);
    for (let start = 0; start < bytes.length; start += MAX_INPUT_BYTES) {
      this.send(bytes.slice(start, start + MAX_INPUT_BYTES));
    }
  }

  resize({ columns, rows }: Size): void {
    this.control({ type: 'resize', columns, rows });
  }

  /** Typing keeps the session alive. Output does not. */
  markUsed(): void {
    const now = performance.now();
    if (now - this.usedAt >= USED_INTERVAL_MS) {
      this.usedAt = now;
      this.control({ type: 'used' });
    }
  }

  private connect(id: string): void {
    this.disconnect();
    const socket = new WebSocket(terminalUrl(id, this.screen.size()));
    socket.binaryType = 'arraybuffer';
    socket.onmessage = ({ data }: MessageEvent<unknown>) => {
      if (data instanceof ArrayBuffer) {
        this.showOutput(new Uint8Array(data));
        return;
      }
      const event = eventSchema.safeParse(JSON.parse(String(data)));
      if (event.success) {
        this.handle(event.data);
      }
    };
    socket.onclose = () => {
      this.show('reconnecting');
      // A WebSocket does not say why it was refused. This finds out if the session ended.
      fetchSession({ isBackground: true }).catch(() => undefined);
      this.retry = setTimeout(() => {
        this.connect(id);
      }, RETRY_DELAY_MS);
    };
    this.socket = socket;
  }

  private disconnect(): void {
    clearTimeout(this.retry);
    this.replayBytes = 0;
    if (this.socket !== null) {
      this.socket.onmessage = null;
      this.socket.onclose = null;
      this.socket.close();
      this.socket = null;
    }
  }

  private handle(event: TerminalEvent): void {
    if (event.type === 'attached') {
      this.screen.reset();
      this.replayBytes = event.replay_bytes;
      if (this.isNew) {
        this.replayBytes = 0;
      }
      this.isNew = false;
      this.isRestored = false;
      this.show('connected');
      return;
    }

    this.disconnect();
    if (event.type === 'taken') {
      this.show('taken');
      return;
    }
    this.forget();
    if (event.type === 'gone' && this.isRestored) {
      this.isRestored = false;
      this.open();
      return;
    }
    this.show(event.type);
  }

  private showOutput(bytes: Uint8Array): void {
    this.screen.write(bytes, () => {
      this.replayBytes = Math.max(0, this.replayBytes - bytes.length);
      this.control({ type: 'received', bytes: bytes.length });
    });
  }

  private forget(): void {
    this.id = null;
    sessionStorage.removeItem(STORAGE_KEY);
  }

  private control(control: Control): void {
    this.send(JSON.stringify(control));
  }

  private send(message: string | Uint8Array<ArrayBuffer>): void {
    if (this.socket?.readyState === WebSocket.OPEN) {
      this.socket.send(message);
    }
  }

  private show(status: Status, error: ApiError | null = null): void {
    if (!this.isStopped) {
      this.onChange({ status, error });
    }
  }
}
