import type { ReactNode } from 'react';
import { Link } from 'react-router';

import { moreAreas } from '../areas/registry';
import { PageTitle } from '../components/PageTitle';

export function MorePage(): ReactNode {
  return (
    <>
      <PageTitle area="More">More</PageTitle>
      <ul className="link-list">
        {moreAreas.map(({ path, name, Badge }) => (
          <li key={path}>
            <Link to={`/${path}`}>
              {name}
              {Badge !== undefined && <Badge />}
            </Link>
          </li>
        ))}
      </ul>
    </>
  );
}
