import { Pencil } from 'lucide-react';
import { useCallback, useRef, useState } from 'react';
import type { ComponentType, ReactNode } from 'react';

import { ErrorNotice } from '../../components/ErrorNotice';
import { ResourceView } from '../../components/ResourceView';
import { CardSkeleton } from '../../components/Skeleton';
import { Section } from '../../components/Section';
import { Button } from '../../components/ui/button';
import { CardPanel } from '../../components/ui/card';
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
  description?: string | undefined;
  Form: ComponentType<EditFormProps>;
  /** What is shown while it is not being edited. */
  children: ReactNode;
  onSaved: () => void;
}

/** Loads the contents only when the user wants to edit, because they can be secret. */
function Editable({ stack, heading, description, Form, children, onSaved }: EditableProps): ReactNode {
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
    <Section
      title={heading}
      description={description}
      headingRef={title}
      status={isSaved && 'Saved. Start the stack to use the change.'}
      action={
        files === null && (
          <Button
            size="sm"
            aria-label={`Edit ${heading.toLowerCase()}`}
            aria-disabled={isBusy}
            onClick={load}
          >
            <Pencil />
            Edit
          </Button>
        )
      }
    >
      <CardPanel className="flex flex-col gap-3 text-sm">
        {error !== null && <ErrorNotice error={error} />}
        {files === null && children}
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
      </CardPanel>
    </Section>
  );
}

function VariableNames({ detail }: { detail: StackDetail }): ReactNode {
  if (detail.variable_names.length === 0) {
    return <p>There are none. Use them for passwords, as {'${NAME}'} in the compose file.</p>;
  }

  return (
    <ul className="flex flex-col gap-1.5 wrap-anywhere">
      {detail.variable_names.map((name) => (
        <li key={name}>
          {name} <span className="text-sm text-muted-foreground">hidden</span>
        </li>
      ))}
    </ul>
  );
}

interface StackFilesSectionProps {
  stack: string;
  path: string | null;
}

export function StackFilesSection({ stack, path }: StackFilesSectionProps): ReactNode {
  const load = useCallback((options: LoadOptions) => fetchStack(stack, options), [stack]);
  const detail = useResource(load);

  return (
    <ResourceView
      resource={detail}
      name="files"
      skeleton={
        <>
          <CardSkeleton hasRows={false} className="h-80" />
          <CardSkeleton />
        </>
      }
    >
      {(loaded) => (
        <>
          <Editable
            stack={stack}
            heading="Compose file"
            description={path ?? undefined}
            Form={ComposeForm}
            onSaved={detail.reload}
          >
            {loaded.has_hidden_values && (
              <p className="text-sm text-muted-foreground">
                Values that may be secret are hidden here. Editing shows them.
              </p>
            )}
            <pre className="rounded-lg border bg-muted p-3.5">{loaded.text}</pre>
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
