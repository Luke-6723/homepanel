import type { Area } from './area';

interface AreaModule {
  area: Area;
}

/** An area appears in the navigation as soon as its folder has an `index.ts`. */
const modules = import.meta.glob<AreaModule>('./*/index.ts', { eager: true });

const groups = [
  { name: 'Server', paths: ['overview', 'storage', 'shares', 'docker', 'cooling'] },
  { name: 'System', paths: ['services', 'logs', 'terminal', 'updates'] },
  { name: 'Manage', paths: ['alerts', 'remote-access', 'activity', 'settings'] },
];

const order = groups.flatMap((group) => group.paths);

const phoneBar: Record<string, string> = {
  overview: 'Home',
  storage: 'Storage',
  docker: 'Docker',
  terminal: 'Shell',
};

export const areas: Area[] = Object.values(modules)
  .map((module) => module.area)
  .sort((first, second) => order.indexOf(first.path) - order.indexOf(second.path));

/** The navigation with its headings. */
export const areaGroups = groups.map(({ name, paths }) => ({
  name,
  areas: areas.filter((area) => paths.includes(area.path)),
}));

/** The areas in the phone's bottom bar, with their short names. */
export const phoneAreas = areas.flatMap((area) => {
  const name = phoneBar[area.path];
  if (name === undefined) {
    return [];
  }
  return [{ ...area, name }];
});

/** The areas that the phone lists under More. */
export const moreAreas = areas.filter((area) => phoneBar[area.path] === undefined);
