import type { ReactNode } from 'react';
import { Link } from 'react-router';

import { PageTitle } from '../components/PageTitle';

export function NotFoundPage(): ReactNode {
  return (
    <>
      <PageTitle area="Not found">There is no page at this address</PageTitle>
      <p>
        <Link to="/" className="standalone-link">
          Go to the first page
        </Link>
      </p>
    </>
  );
}
