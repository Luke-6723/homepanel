// Adapted from coss ui, see LICENSE in this folder.
import { Menu as MenuPrimitive } from '@base-ui/react/menu';
import { Ellipsis } from 'lucide-react';
import type { ReactElement, ReactNode } from 'react';

import { Button } from './button';
import { cn } from './cn';

interface ActionMenuProps {
  /** Names what the actions are for, for example "Actions for /mnt/disk1". */
  label: string;
  children: ReactNode;
}

/** The actions of one row, behind a button with three dots. */
export function ActionMenu({ label, children }: ActionMenuProps): ReactElement {
  return (
    <MenuPrimitive.Root>
      <MenuPrimitive.Trigger aria-label={label} render={<Button variant="ghost" size="icon" />}>
        <Ellipsis />
      </MenuPrimitive.Trigger>
      <MenuPrimitive.Portal>
        <MenuPrimitive.Positioner className="z-50" align="end" sideOffset={4}>
          <MenuPrimitive.Popup
            data-slot="menu-popup"
            className="min-w-40 origin-(--transform-origin) rounded-lg border bg-popover p-1 text-popover-foreground shadow-lg outline-none"
          >
            {children}
          </MenuPrimitive.Popup>
        </MenuPrimitive.Positioner>
      </MenuPrimitive.Portal>
    </MenuPrimitive.Root>
  );
}

const itemVariants = {
  default: '',
  destructive: 'text-destructive-foreground data-highlighted:bg-destructive/16',
};

type MenuItemProps = Omit<MenuPrimitive.Item.Props, 'className'> & {
  variant?: keyof typeof itemVariants;
};

export function MenuItem({ variant = 'default', ...props }: MenuItemProps): ReactElement {
  return (
    <MenuPrimitive.Item
      data-slot="menu-item"
      className={cn(
        'flex min-h-8 cursor-pointer select-none items-center gap-2 rounded-sm px-2 text-sm outline-none data-highlighted:bg-accent pointer-coarse:min-h-11 [&>svg]:size-4 [&>svg]:shrink-0 [&>svg]:opacity-80',
        itemVariants[variant],
      )}
      {...props}
    />
  );
}
