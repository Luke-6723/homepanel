import { ChevronRight } from 'lucide-react';
import type { ReactNode } from 'react';
import { Link } from 'react-router';

import { availableAreas, moreAreas } from '../areas/registry';
import { PageTitle } from '../components/PageTitle';
import { Card } from '../components/ui/card';
import type { Hardware } from '../lib/hardware';

export function MorePage({ hardware }: { hardware: Hardware }): ReactNode {
  return (
    <>
      <PageTitle area="More" />
      <Card>
        <ul>
          {availableAreas(moreAreas, hardware).map(({ path, name, Icon, Badge }) => (
            <li key={path} className="border-t first:border-t-0">
              <Link
                to={`/${path}`}
                data-slot="more-link"
                className="flex min-h-14 items-center gap-3 px-4 font-medium outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset"
              >
                <Icon className="size-5 text-muted-foreground" />
                <span className="flex-1">{name}</span>
                {Badge !== undefined && <Badge />}
                <ChevronRight className="size-4 text-muted-foreground" />
              </Link>
            </li>
          ))}
        </ul>
      </Card>
    </>
  );
}
