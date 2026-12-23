import { FolderOpen, Pencil, Plus, Trash2 } from 'lucide-react';
import { useRef, useState } from 'react';
import type { ReactNode } from 'react';
import { Link } from 'react-router';

import { ConfirmDialog } from '../../components/ConfirmDialog';
import { EmptyState } from '../../components/EmptyState';
import { Notice } from '../../components/Notice';
import { Section } from '../../components/Section';
import { Button } from '../../components/ui/button';
import { ActionMenu, MenuItem } from '../../components/ui/menu';
import { Table, TableCell, TableHead, TableRow, TableRowHead } from '../../components/ui/table';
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
    <TableRow>
      <TableRowHead>
        {path}
        {entry.file !== MAIN_FILE && (
          <span className="block font-normal text-muted-foreground">Stored in {entry.file}</span>
        )}
      </TableRowHead>
      <TableCell className="wrap-anywhere">
        {clients.map((client, index) => (
          <span key={index} className="block">
            {client.host}
            <span className="block text-muted-foreground">
              {client.is_writable && 'Read and write'}
              {!client.is_writable && 'Read only'}
            </span>
          </span>
        ))}
      </TableCell>
      <TableCell className="text-right">
        <ActionMenu label={`Actions for the export ${path}`}>
          <MenuItem onClick={onEdit}>
            <Pencil />
            Edit
          </MenuItem>
          <MenuItem variant="destructive" onClick={onRemove}>
            <Trash2 />
            Remove
          </MenuItem>
        </ActionMenu>
      </TableCell>
    </TableRow>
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
  // The row that had the focus is gone then, so the heading takes it.
  const isRemoved = useRef(false);

  const finish = (done: string): void => {
    setOpen(null);
    setMessage(done);
    onChanged();
  };
  /** Loads again, because a refused change often means that the page is out of date. */
  const cancel = (): void => {
    setOpen(null);
    onChanged();
  };
  const show = (known: NfsExport | null): void => {
    setMessage('');
    setOpen({ known });
  };

  return (
    <>
      {!nfs.is_running && (
        <Notice title="The NFS server is not running">
          <p>
            Nobody can connect. Start nfs-server.service under <Link to="/services">Services</Link>.
          </p>
        </Notice>
      )}
      <Section
        title="NFS exports"
        description="For other Linux computers and media players."
        headingRef={heading}
        status={message}
        action={
          <Button
            variant="default"
            onClick={() => {
              show(null);
            }}
          >
            <Plus />
            Add export
          </Button>
        }
      >
        {nfs.exports.length === 0 && (
          <EmptyState Icon={FolderOpen}>There are no NFS exports yet.</EmptyState>
        )}
        {nfs.exports.length > 0 && (
          <Table>
            <thead>
              <tr>
                <TableHead>Folder</TableHead>
                <TableHead>Clients</TableHead>
                <TableHead className="w-16">
                  <span className="visually-hidden">Actions</span>
                </TableHead>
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
                    setMessage('');
                    setRemoving(entry);
                  }}
                />
              ))}
            </tbody>
          </Table>
        )}
      </Section>

      {open !== null && (
        <ExportForm
          nfs={nfs}
          known={open.known}
          onClose={cancel}
          onSaved={() => {
            finish('The export is saved.');
          }}
        />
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
              heading.current?.focus();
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
    </>
  );
}
