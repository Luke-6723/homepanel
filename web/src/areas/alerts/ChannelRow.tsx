import type { LucideIcon } from 'lucide-react';
import { Send, Trash2 } from 'lucide-react';
import { useRef, useState } from 'react';
import type { ReactNode } from 'react';

import { ConfirmDialog } from '../../components/ConfirmDialog';
import { ErrorNotice } from '../../components/ErrorNotice';
import { Badge } from '../../components/ui/badge';
import { Button } from '../../components/ui/button';
import { ActionMenu, MenuItem } from '../../components/ui/menu';
import { ApiError } from '../../lib/api';
import { channelNames, removeChannel, sendTest } from './api';
import type { Channel } from './api';
import type { Action } from './useAction';

/** What a channel's own form needs to show itself in a dialog. */
export interface ChannelFormProps {
  title: string;
  error: ApiError | null;
  isBusy: boolean;
  /** Closes the dialog when the work succeeds. */
  onSave: (work: () => Promise<void>) => void;
  onClose: () => void;
}

interface ChannelRowProps {
  channel: Channel;
  Icon: LucideIcon;
  isSet: boolean;
  /** Whether messages can be sent. Some channels need another step after saving. */
  isReady: boolean;
  /** Why the last message did not arrive. */
  failure: string | null;
  action: Action;
  /** The step after saving, while it is not done yet. */
  nextStep?: ReactNode;
  menuItems?: ReactNode;
  renderForm: (props: ChannelFormProps) => ReactNode;
  onRemoved: () => void;
  /** Says what this channel is, or where it sends to. */
  children: ReactNode;
}

type StateProps = Pick<ChannelRowProps, 'isSet' | 'isReady' | 'failure'>;

function ChannelState({ isSet, isReady, failure }: StateProps): ReactNode {
  if (!isSet) {
    return <Badge>Not set up</Badge>;
  }
  if (!isReady) {
    return <Badge variant="warning">Sign-in needed</Badge>;
  }
  if (failure !== null) {
    return <Badge variant="error">Not arriving</Badge>;
  }

  return <Badge variant="success">On</Badge>;
}

/** One way of sending. The parts here are the same for all of them. */
export function ChannelRow(props: ChannelRowProps): ReactNode {
  const { channel, Icon, isSet, isReady, failure, action, nextStep, menuItems } = props;
  const { renderForm, onRemoved, children } = props;
  const [dialog, setDialog] = useState<'edit' | 'remove' | null>(null);
  const heading = useRef<HTMLHeadingElement>(null);
  const name = channelNames[channel];
  let editName = 'Set up';
  if (isSet) {
    editName = 'Edit';
  }

  const edit = (): void => {
    action.clear();
    setDialog('edit');
  };
  const close = (): void => {
    action.clear();
    setDialog(null);
  };
  const save = (work: () => Promise<void>): void => {
    action.run(async () => {
      await work();
      setDialog(null);
    }, 'Saved');
  };
  const test = (): void => {
    action.run(() => sendTest(channel), 'The test was sent and accepted.');
  };

  return (
    <li className="flex flex-col gap-3 border-t px-5 py-4 text-sm">
      <div className="flex flex-wrap items-center gap-3">
        <span className="grid size-9 shrink-0 place-content-center rounded-lg bg-muted text-muted-foreground">
          <Icon className="size-4.5" />
        </span>
        <div className="flex-[1_1_170px] wrap-anywhere">
          <div className="flex flex-wrap items-center gap-2">
            <h3 ref={heading} tabIndex={-1} className="font-medium outline-none">
              {name}
            </h3>
            <ChannelState isSet={isSet} isReady={isReady} failure={failure} />
          </div>
          <p className="text-muted-foreground">{children}</p>
        </div>
        <div className="flex items-center gap-1">
          {nextStep}
          <Button size="sm" aria-label={`${editName} ${name}`} onClick={edit}>
            {editName}
          </Button>
          {isSet && (
            <ActionMenu label={`More actions for ${name}`}>
              {isReady && (
                <MenuItem disabled={action.isBusy} onClick={test}>
                  <Send />
                  Send a test
                </MenuItem>
              )}
              {menuItems}
              <MenuItem
                variant="destructive"
                onClick={() => {
                  setDialog('remove');
                }}
              >
                <Trash2 />
                Remove
              </MenuItem>
            </ActionMenu>
          )}
        </div>
      </div>
      {failure !== null && action.error === null && (
        <ErrorNotice
          error={new ApiError('not_arriving', 'The last message did not arrive.', failure)}
        />
      )}
      {action.error !== null && dialog !== 'edit' && <ErrorNotice error={action.error} />}
      <p role="status" className="empty:-mt-3">
        {action.isBusy && 'Working'}
        {!action.isBusy && action.message}
      </p>
      {dialog === 'edit' &&
        renderForm({
          title: name,
          error: action.error,
          isBusy: action.isBusy,
          onSave: save,
          onClose: close,
        })}
      {dialog === 'remove' && (
        <ConfirmDialog
          title={`Stop alerts by ${name}?`}
          action="Remove"
          onConfirm={async () => {
            await removeChannel(channel);
            action.clear();
            onRemoved();
            heading.current?.focus();
          }}
          onClose={() => {
            setDialog(null);
          }}
        >
          <p>
            The saved settings are deleted. Messages that are still waiting are not sent this way.
          </p>
        </ConfirmDialog>
      )}
    </li>
  );
}
