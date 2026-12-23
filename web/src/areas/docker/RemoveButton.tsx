import { useState } from 'react';
import type { ReactNode } from 'react';

import { ConfirmDialog } from '../../components/ConfirmDialog';

interface RemoveButtonProps {
  /** For example "volume". */
  kind: string;
  name: string;
  /** Says what will be lost. */
  children: ReactNode;
  needsTyping?: boolean;
  onConfirm: (typed: string) => Promise<void>;
}

export function RemoveButton(props: RemoveButtonProps): ReactNode {
  const { kind, name, children, needsTyping = false, onConfirm } = props;
  const [isOpen, setIsOpen] = useState(false);

  return (
    <>
      <button
        type="button"
        aria-label={`Remove ${name}`}
        onClick={() => {
          setIsOpen(true);
        }}
      >
        Remove
      </button>
      {isOpen && (
        <ConfirmDialog
          title={`Remove ${kind} ${name}?`}
          action={`Remove ${kind}`}
          {...(needsTyping && { expected: name })}
          onConfirm={onConfirm}
          onClose={() => {
            setIsOpen(false);
          }}
        >
          {children}
        </ConfirmDialog>
      )}
    </>
  );
}
