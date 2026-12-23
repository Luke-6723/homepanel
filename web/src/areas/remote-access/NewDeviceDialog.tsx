import { useEffect, useId, useRef } from 'react';
import type { ReactNode } from 'react';

import { QrCode } from './QrCode';

/** WireGuard takes the name of the tunnel from the name of the file. */
const FILE_NAME = 'homepanel.conf';

interface NewDeviceDialogProps {
  name: string;
  config: string;
  onClose: () => void;
}

function saveFile(contents: string): void {
  const address = URL.createObjectURL(new Blob([contents], { type: 'application/octet-stream' }));
  const link = document.createElement('a');
  link.href = address;
  link.download = FILE_NAME;
  link.click();
  URL.revokeObjectURL(address);
}

/** The only place that ever shows a device's private key. */
export function NewDeviceDialog({ name, config, onClose }: NewDeviceDialogProps): ReactNode {
  const dialog = useRef<HTMLDialogElement>(null);
  const headingId = useId();

  useEffect(() => {
    dialog.current?.showModal();
  }, []);

  return (
    <dialog ref={dialog} aria-labelledby={headingId} onClose={onClose}>
      <div className="dialog-body">
        <h2 id={headingId}>Connect {name}</h2>
        <p>
          Scan this code in the WireGuard app, or save the file and import it there. It is shown
          only once, and anyone who has it can connect as this device.
        </p>
        <QrCode text={config} label={`QR code with the configuration of ${name}`} />
        <details>
          <summary>Show the file as text</summary>
          <pre>{config}</pre>
        </details>
        <div className="row">
          <button
            type="button"
            className="primary"
            onClick={() => {
              saveFile(config);
            }}
          >
            Save file
          </button>
          <button
            type="button"
            onClick={() => {
              dialog.current?.close();
            }}
          >
            Close
          </button>
        </div>
      </div>
    </dialog>
  );
}
