import { useRef, useState } from 'react';
import type { ReactNode, SubmitEvent } from 'react';

import { ConfirmDialog } from '../../components/ConfirmDialog';
import { ErrorNotice } from '../../components/ErrorNotice';
import { ApiError } from '../../lib/api';
import { channelNames, removeChannel, sendTest } from './api';
import type { Channel } from './api';
import type { Action } from './useAction';

interface ChannelPanelProps {
  channel: Channel;
  isSet: boolean;
  /** Why the last message did not arrive. */
  failure: string | null;
  action: Action;
  onSave: () => void;
  onRemoved: () => void;
  children: ReactNode;
}

function ChannelTag({ isSet, failure }: Pick<ChannelPanelProps, 'isSet' | 'failure'>): ReactNode {
  if (!isSet) {
    return <span className="tag">Not set up</span>;
  }
  if (failure !== null) {
    return <span className="tag failed">Not arriving</span>;
  }

  return <span className="tag">On</span>;
}

/** The parts that are the same for every way of sending. */
export function ChannelPanel(props: ChannelPanelProps): ReactNode {
  const { channel, isSet, failure, action, onSave, onRemoved, children } = props;
  const [isRemoving, setIsRemoving] = useState(false);
  const heading = useRef<HTMLHeadingElement>(null);
  const name = channelNames[channel];

  const save = (event: SubmitEvent<HTMLFormElement>): void => {
    event.preventDefault();
    onSave();
  };
  const test = (): void => {
    action.run(() => sendTest(channel), `The test was sent. Look for it in ${name}.`);
  };

  return (
    <>
      <form className="panel" onSubmit={save}>
        <div className="row">
          <h2 ref={heading} tabIndex={-1}>
            {name}
          </h2>
          <ChannelTag isSet={isSet} failure={failure} />
        </div>
        {failure !== null && action.error === null && (
          <ErrorNotice
            error={new ApiError('not_arriving', 'The last message did not arrive.', failure)}
          />
        )}
        {children}
        {action.error !== null && <ErrorNotice error={action.error} />}
        <div className="row">
          <button type="submit" className="primary" aria-disabled={action.isBusy}>
            Save
          </button>
          {isSet && (
            <>
              <button type="button" aria-disabled={action.isBusy} onClick={test}>
                Send a test
              </button>
              <button
                type="button"
                onClick={() => {
                  setIsRemoving(true);
                }}
              >
                Remove
              </button>
            </>
          )}
        </div>
        <p role="status">
          {action.isBusy && 'Working'}
          {!action.isBusy && action.message}
        </p>
      </form>
      {isRemoving && (
        <ConfirmDialog
          title={`Stop alerts by ${name}?`}
          action="Remove"
          onConfirm={async () => {
            await removeChannel(channel);
            action.clear();
            onRemoved();
          }}
          onClose={() => {
            setIsRemoving(false);
            heading.current?.focus();
          }}
        >
          <p>
            The saved settings are deleted. Messages that are still waiting are not sent this way.
          </p>
        </ConfirmDialog>
      )}
    </>
  );
}
