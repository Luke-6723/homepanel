import { useState } from 'react';
import type { ReactNode } from 'react';

import { ErrorNotice } from '../../components/ErrorNotice';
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

  const choose = (chosen: Theme): void => {
    const previous = theme;
    setTheme(chosen);
    applyTheme(chosen);
    setError(null);

    changeSettings({ theme: chosen }).catch((reason: unknown) => {
      setTheme(previous);
      applyTheme(previous);
      setError(toApiError(reason));
    });
  };

  return (
    <form className="panel">
      <h2 id="theme-heading">Theme</h2>
      <div role="radiogroup" aria-labelledby="theme-heading">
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
    </form>
  );
}
