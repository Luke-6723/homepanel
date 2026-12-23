import { Plus } from 'lucide-react';
import { useState } from 'react';
import type { ReactNode } from 'react';

import { FormDialog } from '../../components/FormDialog';
import { saveExport } from './api';
import type { ExportClient, Nfs, NfsExport } from './api';
import { useSave } from './useSave';
import { Button } from '../../components/ui/button';

const newClient: ExportClient = {
  host: '',
  is_writable: true,
  options: 'sync,no_subtree_check',
};

interface ClientFieldsProps {
  client: ExportClient;
  number: number;
  canRemove: boolean;
  onChange: (part: Partial<ExportClient>) => void;
  onRemove: () => void;
}

function ClientFields(props: ClientFieldsProps): ReactNode {
  const { client, number, canRemove, onChange, onRemove } = props;
  let access = 'ro';
  if (client.is_writable) {
    access = 'rw';
  }

  return (
    <fieldset className="grid gap-3 rounded-xl border p-4 sm:grid-cols-2">
      <legend className="px-1 text-sm font-semibold">Client {number}</legend>
      <label>
        Address, network or name
        <input
          required
          autoComplete="off"
          autoCapitalize="none"
          spellCheck={false}
          placeholder="192.0.2.0/24"
          value={client.host}
          onChange={(event) => {
            onChange({ host: event.target.value });
          }}
        />
      </label>
      <label>
        Access
        <select
          value={access}
          onChange={(event) => {
            onChange({ is_writable: event.target.value === 'rw' });
          }}
        >
          <option value="rw">Read and write</option>
          <option value="ro">Read only</option>
        </select>
      </label>
      <label className="sm:col-span-2">
        Other options, with commas between them
        <input
          autoComplete="off"
          autoCapitalize="none"
          spellCheck={false}
          value={client.options}
          onChange={(event) => {
            onChange({ options: event.target.value });
          }}
        />
      </label>
      {canRemove && (
        <Button
          size="sm"
          className="justify-self-start"
          aria-label={`Remove client ${String(number)}`}
          onClick={onRemove}
        >
          Remove
        </Button>
      )}
    </fieldset>
  );
}

interface ExportFormProps {
  nfs: Nfs;
  /** Empty for a new export. */
  known: NfsExport | null;
  onSaved: () => void;
  onClose: () => void;
}

export function ExportForm({ nfs, known, onSaved, onClose }: ExportFormProps): ReactNode {
  const [path, setPath] = useState(known?.settings.path ?? '');
  const [clients, setClients] = useState(known?.settings.clients ?? [newClient]);
  const save = useSave(onSaved);

  let title = 'New export';
  let action = 'Create export';
  if (known !== null) {
    title = `Edit ${known.settings.path}`;
    action = 'Save export';
  }

  const changeClient = (changed: number, part: Partial<ExportClient>): void => {
    setClients((current) =>
      current.map((client, index) => {
        if (index !== changed) {
          return client;
        }
        return { ...client, ...part };
      }),
    );
  };
  const submit = (): void => {
    const trimmed = clients.map((client) => ({
      ...client,
      host: client.host.trim(),
      options: client.options.trim(),
    }));
    save.run(() => saveExport(nfs, known, { path: path.trim(), clients: trimmed }));
  };

  return (
    <FormDialog
      title={title}
      action={action}
      error={save.error}
      isBusy={save.isSaving}
      onSubmit={submit}
      onClose={onClose}
    >
      <label>
        Folder on the server
        <input
          required
          autoComplete="off"
          autoCapitalize="none"
          spellCheck={false}
          placeholder="/srv/media"
          value={path}
          onChange={(event) => {
            setPath(event.target.value);
          }}
        />
      </label>
      {known !== null && known.defaults !== '' && (
        <p className="text-sm text-muted-foreground">These options apply to every client: {known.defaults}</p>
      )}
      {clients.map((client, index) => (
        <ClientFields
          // Clients have no name of their own, and only their position tells them apart.
          key={index}
          client={client}
          number={index + 1}
          canRemove={clients.length > 1}
          onChange={(part) => {
            changeClient(index, part);
          }}
          onRemove={() => {
            setClients((current) => current.filter((_, position) => position !== index));
          }}
        />
      ))}
      <Button
        className="self-start"
        onClick={() => {
          setClients((current) => [...current, newClient]);
        }}
      >
        <Plus />
        Add client
      </Button>
      <p className="text-sm text-muted-foreground">
        NFS has no passwords. Everybody at these addresses can connect, so name only computers and
        networks you trust. * means everybody.
      </p>
    </FormDialog>
  );
}
