import { useRef, useState } from 'react';
import type { ReactNode } from 'react';

import { ErrorNotice } from '../../components/ErrorNotice';
import { Section } from '../../components/Section';
import { CardPanel } from '../../components/ui/card';
import { changeSettings, toApiError } from '../../lib/api';
import type { ApiError } from '../../lib/api';
import type { Theme } from '../../lib/schemas';
import { applyTheme } from '../../lib/theme';

const themes: { value: Theme; name: string }[] = [
  { value: 'dark', name: 'Dark' },
  { value: 'light', name: 'Light' },
  { value: 'system', name: 'Follow the system' },
];

export function ThemeForm({ savedTheme }: { savedTheme: Theme }): ReactNode {
  const [theme, setTheme] = useState(savedTheme);
  const [error, setError] = useState<ApiError | null>(null);
  const saved = useRef(savedTheme);
  const wanted = useRef(savedTheme);
  const isSaving = useRef(false);

  const show = (shown: Theme): void => {
    wanted.current = shown;
    setTheme(shown);
    applyTheme(shown);
  };

  // One request at a time, so that quick choices cannot be saved out of order.
  const saveLatest = async (): Promise<void> => {
    if (isSaving.current) {
      return;
    }
    isSaving.current = true;

    while (wanted.current !== saved.current) {
      const chosen = wanted.current;
      try {
        await changeSettings({ theme: chosen });
        saved.current = chosen;
      } catch (reason) {
        if (wanted.current === chosen) {
          show(saved.current);
          setError(toApiError(reason));
        }
      }
    }
    isSaving.current = false;
  };

  const choose = (chosen: Theme): void => {
    setError(null);
    show(chosen);
    void saveLatest();
  };

  return (
    <Section title="Theme">
      <CardPanel className="flex flex-col gap-3">
        <div role="radiogroup" aria-label="Theme">
          {themes.map((option) => (
            <label key={option.value} className="choice">
              <input
                type="radio"
                name="theme"
                value={option.value}
                checked={theme === option.value}
                onChange={() => {
                  choose(option.value);
                }}
              />
              {option.name}
            </label>
          ))}
        </div>
        {error !== null && <ErrorNotice error={error} />}
      </CardPanel>
    </Section>
  );
}
