import { themeSchema } from './schemas';
import type { Theme } from './schemas';

const STORAGE_KEY = 'homepanel-theme';
const prefersLight = window.matchMedia('(prefers-color-scheme: light)');

function resolve(theme: Theme): 'dark' | 'light' {
  if (theme !== 'system') {
    return theme;
  }
  if (prefersLight.matches) {
    return 'light';
  }

  return 'dark';
}

function rememberedTheme(): Theme {
  const remembered = themeSchema.safeParse(localStorage.getItem(STORAGE_KEY));

  return remembered.data ?? 'dark';
}

function show(theme: Theme): void {
  document.documentElement.dataset.theme = resolve(theme);
}

/** The copy in the browser is only for the sign-in page, which cannot read the settings. */
export function applyTheme(theme: Theme): void {
  localStorage.setItem(STORAGE_KEY, theme);
  show(theme);
}

export function startTheme(): void {
  show(rememberedTheme());
  prefersLight.addEventListener('change', () => {
    show(rememberedTheme());
  });
}
