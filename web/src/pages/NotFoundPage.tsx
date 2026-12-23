import type { ReactNode } from 'react';
import { Link } from 'react-router';

import { PageTitle } from '../components/PageTitle';
import { Button } from '../components/ui/button';

export function NotFoundPage(): ReactNode {
  return (
    <>
      <PageTitle area="Not found">There is no page at this address</PageTitle>
      <Button className="self-start" render={<Link to="/" />}>
        Go to the first page
      </Button>
    </>
  );
}
