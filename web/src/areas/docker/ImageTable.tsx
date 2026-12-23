import type { ReactNode } from 'react';

import { Time } from '../../components/Time';
import { formatBytes } from '../../lib/format';
import { removeImage } from './api';
import type { Image } from './api';
import { usedBy } from './describe';
import { RemoveButton } from './RemoveButton';

const SHORT_ID = /^sha256:(.{12}).*$/;

function ImageRow({ image }: { image: Image }): ReactNode {
  const name = image.tags[0] ?? image.id.replace(SHORT_ID, '$1');

  return (
    <tr>
      <th scope="row">
        {image.tags.length === 0 && `Without a name (${name})`}
        {image.tags.map((tag) => (
          <span key={tag} className="line">
            {tag}
          </span>
        ))}
        <span className="secondary line">
          Made <Time at={image.created_at} />
        </span>
      </th>
      <td>{formatBytes(image.size)}</td>
      <td>{usedBy(image.used_by)}</td>
      <td>
        {image.used_by.length === 0 && (
          <RemoveButton kind="image" name={name} onConfirm={() => removeImage(image.id)}>
            <p>
              Docker gets it again when a container needs it, unless it was built on this server.
            </p>
          </RemoveButton>
        )}
      </td>
    </tr>
  );
}

export function ImageTable({ images }: { images: Image[] }): ReactNode {
  if (images.length === 0) {
    return <p>There are no images. Docker gets one when a stack first needs it.</p>;
  }

  return (
    <table className="docker-table">
      <thead>
        <tr>
          <th scope="col">Image</th>
          <th scope="col">Size</th>
          <th scope="col">Used by</th>
          <th scope="col">Action</th>
        </tr>
      </thead>
      <tbody>
        {images.map((image) => (
          <ImageRow key={image.id} image={image} />
        ))}
      </tbody>
    </table>
  );
}
