import { Layers } from 'lucide-react';
import type { ReactNode } from 'react';

import { Time } from '../../components/Time';
import { Table, TableCell, TableHead, TableRow, TableRowHead } from '../../components/ui/table';
import { EmptyState } from '../../components/EmptyState';
import { Card } from '../../components/ui/card';
import { formatBytes } from '../../lib/format';
import { removeImage } from './api';
import type { Image } from './api';
import { usedBy } from './describe';
import { RowRemoval } from './RowRemoval';

const SHORT_ID = /^sha256:(.{12}).*$/;

function ImageRow({ image }: { image: Image }): ReactNode {
  const name = image.tags[0] ?? image.id.replace(SHORT_ID, '$1');

  return (
    <TableRow>
      <TableRowHead>
        {image.tags.length === 0 && `Without a name (${name})`}
        {image.tags.map((tag) => (
          <span key={tag} className="block">
            {tag}
          </span>
        ))}
        <span className="block font-normal text-muted-foreground">
          Made <Time at={image.created_at} />
        </span>
      </TableRowHead>
      <TableCell className="whitespace-nowrap max-sm:hidden">{formatBytes(image.size)}</TableCell>
      <TableCell>{usedBy(image.used_by)}</TableCell>
      <TableCell className="text-right">
        {image.used_by.length === 0 && (
          <RowRemoval kind="image" name={name} onConfirm={() => removeImage(image.id)}>
            <p>
              Docker gets it again when a container needs it, unless it was built on this server.
            </p>
          </RowRemoval>
        )}
      </TableCell>
    </TableRow>
  );
}

export function ImageTable({ images }: { images: Image[] }): ReactNode {
  if (images.length === 0) {
    return (
      <Card>
        <EmptyState Icon={Layers}>
          There are no images. Docker gets one when a stack first needs it.
        </EmptyState>
      </Card>
    );
  }

  return (
    <Card className="overflow-hidden">
      <Table>
        <thead>
          <tr>
            <TableHead>Image</TableHead>
            <TableHead className="max-sm:hidden">Size</TableHead>
            <TableHead>Used by</TableHead>
            <TableHead className="w-16">
              <span className="visually-hidden">Actions</span>
            </TableHead>
          </tr>
        </thead>
        <tbody>
          {images.map((image) => (
            <ImageRow key={image.id} image={image} />
          ))}
        </tbody>
      </Table>
    </Card>
  );
}
