import type { Session } from './schemas';

/** The parts that only some servers have. */
export interface Hardware {
  hasGraphicsCard: boolean;
  hasLights: boolean;
  hasRunners: boolean;
}

const GRAPHICS_CARD_KEY = 'homepanel-graphics-card';
const LIGHTS_KEY = 'homepanel-lights';
const RUNNERS_KEY = 'homepanel-runners';

export function hardwareOf(session: Session): Hardware {
  return {
    hasGraphicsCard: session.has_graphics_card,
    hasLights: session.has_lights,
    hasRunners: session.has_runners,
  };
}

export function rememberHardware({ hasGraphicsCard, hasLights, hasRunners }: Hardware): void {
  localStorage.setItem(GRAPHICS_CARD_KEY, String(hasGraphicsCard));
  localStorage.setItem(LIGHTS_KEY, String(hasLights));
  localStorage.setItem(RUNNERS_KEY, String(hasRunners));
}

/** Keeps the navigation from moving when the server has answered. */
export function rememberedHardware(): Hardware {
  return {
    hasGraphicsCard: localStorage.getItem(GRAPHICS_CARD_KEY) === 'true',
    hasLights: localStorage.getItem(LIGHTS_KEY) === 'true',
    hasRunners: localStorage.getItem(RUNNERS_KEY) === 'true',
  };
}
