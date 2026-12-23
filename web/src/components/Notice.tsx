import { Info, TriangleAlert } from 'lucide-react';
import type { ReactNode } from 'react';

import { cn } from './ui/cn';

const variants = {
  info: { box: 'bg-card', Icon: Info, color: 'text-muted-foreground' },
  warning: {
    box: 'border-warning/25 bg-warning/8',
    Icon: TriangleAlert,
    color: 'text-warning-foreground',
  },
  error: {
    box: 'border-destructive/40 bg-destructive/10',
    Icon: TriangleAlert,
    color: 'text-destructive-foreground',
  },
};

interface NoticeProps {
  title?: string;
  children: ReactNode;
  action?: ReactNode;
  variant?: keyof typeof variants;
  /** For what must be read out when it appears. */
  role?: 'alert';
}

/** Something about this page that needs attention. For a failed action, use `ErrorNotice`. */
export function Notice(props: NoticeProps): ReactNode {
  const { title, children, action, variant = 'warning', role } = props;
  const { box, Icon, color } = variants[variant];

  return (
    <div
      role={role}
      className={cn(
        'flex flex-wrap items-center gap-x-4 gap-y-3 rounded-xl border px-4 py-3 text-sm',
        box,
      )}
    >
      <Icon className={cn('size-4.5 shrink-0', color)} />
      <div className="flex-[1_1_220px]">
        {title !== undefined && <p className="font-semibold">{title}</p>}
        {children}
      </div>
      {action}
    </div>
  );
}
