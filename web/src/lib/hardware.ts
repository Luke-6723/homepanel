import type { Session } from './schemas';

/** The parts that only some servers have. */
export interface Hardware {
  hasGraphicsCard: boolean;
  hasLights: boolean;
}

const GRAPHICS_CARD_KEY = 'homepanel-graphics-card';
const LIGHTS_KEY = 'homepanel-lights';

export function hardwareOf(session: Session): Hardware {
  return { hasGraphicsCard: session.has_graphics_card, hasLights: session.has_lights };
}

export function rememberHardware({ hasGraphicsCard, hasLights }: Hardware): void {
  localStorage.setItem(GRAPHICS_CARD_KEY, String(hasGraphicsCard));
  localStorage.setItem(LIGHTS_KEY, String(hasLights));
}

/** Keeps the navigation from moving when the server has answered. */
export function rememberedHardware(): Hardware {
  return {
    hasGraphicsCard: localStorage.getItem(GRAPHICS_CARD_KEY) === 'true',
    hasLights: localStorage.getItem(LIGHTS_KEY) === 'true',
  };
}
