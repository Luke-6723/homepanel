import { useRef, useState } from 'react';
import type { ReactNode } from 'react';
import { Link } from 'react-router';

import { ConfirmDialog } from '../../components/ConfirmDialog';
import { removeExport } from './api';
import type { Nfs, NfsExport } from './api';
import { ExportForm } from './ExportForm';

const MAIN_FILE = '/etc/exports';

interface ExportRowProps {
  entry: NfsExport;
  onEdit: () => void;
  onRemove: () => void;
}

function ExportRow({ entry, onEdit, onRemove }: ExportRowProps): ReactNode {
  const { path, clients } = entry.settings;

  return (
    <tr>
      <th scope="row">
        {path}
        {entry.file !== MAIN_FILE && <span className="secondary line">Stored in {entry.file}</span>}
      </th>
      <td>
        {clients.map((client, index) => (
          <span key={index} className="line">
            {client.host}
            <span className="secondary line">
              {client.is_writable && 'Read and write'}
              {!client.is_writable && 'Read only'}
            </span>
          </span>
        ))}
      </td>
      <td className="shares-actions">
        <div className="row">
          <button type="button" aria-label={`Edit the export ${path}`} onClick={onEdit}>
            Edit
          </button>
          <button type="button" aria-label={`Remove the export ${path}`} onClick={onRemove}>
            Remove
          </button>
        </div>
      </td>
    </tr>
  );
}

interface NfsSectionProps {
  nfs: Nfs;
  onChanged: () => void;
}

export function NfsSection({ nfs, onChanged }: NfsSectionProps): ReactNode {
  const [open, setOpen] = useState<{ known: NfsExport | null } | null>(null);
  const [removing, setRemoving] = useState<NfsExport | null>(null);
  const [message, setMessage] = useState('');
  const heading = useRef<HTMLHeadingElement>(null);
  // The dialog gives focus back when it closes, and only then can the heading take it.
  const isRemoved = useRef(false);

  const close = (): void => {
    setOpen(null);
    heading.current?.focus();
  };
  /** Loads again, because a refused change often means that the page is out of date. */
  const cancel = (): void => {
    close();
    onChanged();
  };
  const finish = (done: string): void => {
    close();
    setMessage(done);
    onChanged();
  };
  const show = (known: NfsExport | null): void => {
    setMessage('');
    setOpen({ known });
  };

  return (
    <section className="shares-section">
      <div className="row shares-heading">
        <h2 ref={heading} tabIndex={-1}>
          NFS exports
        </h2>
        {open === null && (
          <button
            type="button"
            className="primary"
            onClick={() => {
              show(null);
            }}
          >
            Add export
          </button>
        )}
      </div>
      <p className="secondary">For other Linux computers and media players.</p>
      <p role="status">{message}</p>
      {!nfs.is_running && (
        <p className="notice shares-warning">
          <span>
            The NFS server is not running, so nobody can connect. Start nfs-server.service under{' '}
            <Link to="/services">Services</Link>.
          </span>
        </p>
      )}

      {open !== null && (
        <ExportForm
          key={open.known?.line}
          nfs={nfs}
          known={open.known}
          onCancel={cancel}
          onSaved={() => {
            finish('The export is saved.');
          }}
        />
      )}

      {nfs.exports.length === 0 && <p>There are no NFS exports yet.</p>}
      {nfs.exports.length > 0 && (
        <table>
          <thead>
            <tr>
              <th scope="col">Folder</th>
              <th scope="col">Clients</th>
              <th scope="col" className="shares-actions">
                Actions
              </th>
            </tr>
          </thead>
          <tbody>
            {nfs.exports.map((entry) => (
              <ExportRow
                key={`${entry.file} ${String(entry.line)}`}
                entry={entry}
                onEdit={() => {
                  show(entry);
                }}
                onRemove={() => {
                  setRemoving(entry);
                }}
              />
            ))}
          </tbody>
        </table>
      )}

      {removing !== null && (
        <ConfirmDialog
          title={`Remove the export ${removing.settings.path}?`}
          action="Remove export"
          onConfirm={async () => {
            await removeExport(removing);
            isRemoved.current = true;
          }}
          onClose={() => {
            setRemoving(null);
            if (isRemoved.current) {
              isRemoved.current = false;
              finish(`The export ${removing.settings.path} is removed.`);
            }
          }}
        >
          <p>
            Computers that use it now lose the connection. The files in the folder stay on the
            server.
          </p>
        </ConfirmDialog>
      )}
    </section>
  );
}
