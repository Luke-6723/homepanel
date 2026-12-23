import type { ReactNode } from 'react';

import { Button } from '../../components/ui/button';
import { Dialog, DialogFooter, DialogPanel } from '../../components/ui/dialog';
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
  return (
    <Dialog title={`Connect ${name}`} onClose={onClose}>
      <DialogPanel>
        <p>
          Scan this code in the WireGuard app, or save the file and import it there. It is shown
          only once, and anyone who has it can connect as this device.
        </p>
        <QrCode text={config} label={`QR code with the configuration of ${name}`} />
        <details>
          <summary>Show the file as text</summary>
          <pre className="mt-2 rounded-lg border bg-muted p-3">{config}</pre>
        </details>
      </DialogPanel>
      <DialogFooter closeName="Done">
        <Button
          variant="default"
          onClick={() => {
            saveFile(config);
          }}
        >
          Save file
        </Button>
      </DialogFooter>
    </Dialog>
  );
}
