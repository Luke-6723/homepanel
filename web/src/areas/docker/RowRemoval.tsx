import { Trash2 } from 'lucide-react';
import { useState } from 'react';
import type { ReactNode } from 'react';

import { ConfirmDialog } from '../../components/ConfirmDialog';
import { ActionMenu, MenuItem } from '../../components/ui/menu';

interface RowRemovalProps {
  /** For example "volume". */
  kind: string;
  name: string;
  /** Says what will be lost. */
  children: ReactNode;
  needsTyping?: boolean;
  onConfirm: (typed: string) => Promise<void>;
}

/** The menu of a row where removing is all that can be done. */
export function RowRemoval(props: RowRemovalProps): ReactNode {
  const { kind, name, children, needsTyping = false, onConfirm } = props;
  const [isOpen, setIsOpen] = useState(false);

  return (
    <>
      <ActionMenu label={`Actions for ${name}`}>
        <MenuItem
          variant="destructive"
          onClick={() => {
            setIsOpen(true);
          }}
        >
          <Trash2 />
          Remove
        </MenuItem>
      </ActionMenu>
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
