// Adapted from coss ui, see LICENSE in this folder.
import { Dialog as DialogPrimitive } from '@base-ui/react/dialog';
import { X } from 'lucide-react';
import type { ReactElement, ReactNode } from 'react';

import { Button } from './button';

interface DialogProps {
  title: string;
  children: ReactNode;
  onClose: () => void;
}

/**
 * Show it by rendering it. It keeps focus inside and gives it back after. A click outside does
 * not close it, so that nothing typed or shown only once is lost by accident.
 */
export function Dialog({ title, children, onClose }: DialogProps): ReactElement {
  return (
    <DialogPrimitive.Root
      open
      disablePointerDismissal
      onOpenChange={(isOpen) => {
        if (!isOpen) {
          onClose();
        }
      }}
    >
      <DialogPrimitive.Portal>
        <DialogPrimitive.Backdrop className="fixed inset-0 z-40 bg-black/50 backdrop-blur-sm" />
        <DialogPrimitive.Viewport className="fixed inset-0 z-50 grid grid-rows-[1fr_auto_2fr] justify-items-center p-4 max-sm:grid-rows-[1fr_auto] max-sm:p-0 max-sm:pt-12">
          <DialogPrimitive.Popup
            data-slot="dialog-popup"
            className="relative row-start-2 flex max-h-full min-h-0 w-full max-w-lg flex-col rounded-2xl border bg-popover text-popover-foreground shadow-xl outline-none max-sm:max-w-none max-sm:rounded-b-none"
          >
            <DialogPrimitive.Title
              data-slot="dialog-title"
              className="px-6 pt-5 pr-14 pb-3 text-lg font-semibold wrap-anywhere"
            >
              {title}
            </DialogPrimitive.Title>
            {children}
            <DialogPrimitive.Close
              aria-label="Close"
              render={<Button variant="ghost" size="icon" className="absolute top-3.5 right-3.5" />}
            >
              <X />
            </DialogPrimitive.Close>
          </DialogPrimitive.Popup>
        </DialogPrimitive.Viewport>
      </DialogPrimitive.Portal>
    </DialogPrimitive.Root>
  );
}

export function DialogPanel({ children }: { children: ReactNode }): ReactElement {
  return (
    <div
      data-slot="dialog-panel"
      className="flex min-h-0 flex-col gap-3.5 overflow-y-auto px-6 pt-1 pb-6"
    >
      {children}
    </div>
  );
}

interface DialogFooterProps {
  children: ReactNode;
  closeName?: string;
}

/** Cancel comes first, so that it gets the focus when there is nothing to fill in. */
export function DialogFooter({ children, closeName = 'Cancel' }: DialogFooterProps): ReactElement {
  return (
    <div
      data-slot="dialog-footer"
      className="flex flex-col-reverse gap-2 rounded-b-2xl border-t bg-muted px-6 py-4 sm:flex-row sm:justify-end"
    >
      <DialogPrimitive.Close render={<Button />}>{closeName}</DialogPrimitive.Close>
      {children}
    </div>
  );
}
