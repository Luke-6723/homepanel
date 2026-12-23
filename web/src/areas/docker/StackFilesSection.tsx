import { useCallback, useRef, useState } from 'react';
import type { ComponentType, ReactNode } from 'react';

import { ErrorNotice } from '../../components/ErrorNotice';
import { ResourceView } from '../../components/ResourceView';
import type { LoadOptions } from '../../lib/api';
import { useResource } from '../../lib/useResource';
import { fetchStack, fetchStackFiles } from './api';
import type { StackDetail, StackFiles } from './api';
import { ComposeForm } from './ComposeForm';
import type { EditFormProps } from './ComposeForm';
import { useAction } from './useAction';
import { VariablesForm } from './VariablesForm';

interface EditableProps {
  stack: string;
  heading: string;
  Form: ComponentType<EditFormProps>;
  /** What is shown while it is not being edited. */
  children: ReactNode;
  onSaved: () => void;
}

/** Loads the contents only when the user wants to edit, because they can be secret. */
function Editable({ stack, heading, Form, children, onSaved }: EditableProps): ReactNode {
  const [files, setFiles] = useState<StackFiles | null>(null);
  const [version, setVersion] = useState(0);
  const [isSaved, setIsSaved] = useState(false);
  const { error, isBusy, run } = useAction();
  const title = useRef<HTMLHeadingElement>(null);

  const load = (): void => {
    setIsSaved(false);
    run(async () => {
      setFiles(await fetchStackFiles(stack));
      setVersion((current) => current + 1);
    });
  };
  const close = (): void => {
    setFiles(null);
    title.current?.focus();
  };

  return (
    <section className="docker-section">
      <h2 ref={title} tabIndex={-1}>
        {heading}
      </h2>
      <p role="status">{isSaved && 'Saved. Start the stack to use the change.'}</p>
      {error !== null && <ErrorNotice error={error} />}
      {files === null && (
        <>
          {children}
          <button
            type="button"
            className="fit"
            aria-label={`Edit ${heading.toLowerCase()}`}
            aria-disabled={isBusy}
            onClick={load}
          >
            Edit
          </button>
        </>
      )}
      {files !== null && (
        <Form
          key={version}
          stack={stack}
          files={files}
          onSaved={() => {
            setIsSaved(true);
            close();
            onSaved();
          }}
          onCancel={close}
          onReload={load}
        />
      )}
    </section>
  );
}

function VariableNames({ detail }: { detail: StackDetail }): ReactNode {
  if (detail.variable_names.length === 0) {
    return <p>There are none. Use them for passwords, as {'${NAME}'} in the compose file.</p>;
  }

  return (
    <ul className="docker-names">
      {detail.variable_names.map((name) => (
        <li key={name}>
          {name} <span className="secondary">hidden</span>
        </li>
      ))}
    </ul>
  );
}

export function StackFilesSection({ stack }: { stack: string }): ReactNode {
  const load = useCallback((options: LoadOptions) => fetchStack(stack, options), [stack]);
  const detail = useResource(load);

  return (
    <ResourceView resource={detail}>
      {(loaded) => (
        <>
          <Editable
            stack={stack}
            heading="Compose file"
            Form={ComposeForm}
            onSaved={detail.reload}
          >
            {loaded.has_hidden_values && (
              <p className="secondary">
                Values that may be secret are hidden here. Editing shows them.
              </p>
            )}
            <pre>{loaded.text}</pre>
          </Editable>
          <Editable
            stack={stack}
            heading="Environment values"
            Form={VariablesForm}
            onSaved={detail.reload}
          >
            <VariableNames detail={loaded} />
          </Editable>
        </>
      )}
    </ResourceView>
  );
}
