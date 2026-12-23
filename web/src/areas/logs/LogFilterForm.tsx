import { Search } from 'lucide-react';
import { useState } from 'react';
import type { ReactNode, SubmitEvent } from 'react';

import { periods, priorityChoices } from './filter';
import type { Filter } from './filter';
import { Button } from '../../components/ui/button';

interface FieldProps {
  name: string;
  value: string;
  onChange: (value: string) => void;
}

interface ChoiceFieldProps extends FieldProps {
  choices: { value: string; name: string }[];
}

function ChoiceField({ name, value, onChange, choices }: ChoiceFieldProps): ReactNode {
  return (
    <label>
      {name}
      <select
        value={value}
        onChange={(event) => {
          onChange(event.target.value);
        }}
      >
        {choices.map((choice) => (
          <option key={choice.value} value={choice.value}>
            {choice.name}
          </option>
        ))}
      </select>
    </label>
  );
}

function TimeField({ name, value, onChange }: FieldProps): ReactNode {
  return (
    <label>
      {name}
      <input
        type="datetime-local"
        value={value}
        onChange={(event) => {
          onChange(event.target.value);
        }}
      />
    </label>
  );
}

interface LogFilterFormProps {
  applied: Filter;
  onApply: (filter: Filter) => void;
}

/** Nothing is searched until the form is sent, because a search can take long. */
export function LogFilterForm({ applied, onApply }: LogFilterFormProps): ReactNode {
  const [draft, setDraft] = useState(applied);
  const set = (change: Partial<Filter>): void => {
    setDraft((current) => ({ ...current, ...change }));
  };

  const submit = (event: SubmitEvent<HTMLFormElement>): void => {
    event.preventDefault();
    onApply(draft);
  };

  return (
    <form
      className="grid grid-cols-[repeat(auto-fit,minmax(min(100%,150px),1fr))] items-end gap-3"
      role="search" onSubmit={submit}>
      <label>
        Unit
        <input
          type="text"
          autoCapitalize="none"
          autoComplete="off"
          spellCheck={false}
          placeholder="Any"
          value={draft.unit}
          onChange={(event) => {
            set({ unit: event.target.value });
          }}
        />
      </label>
      <ChoiceField
        name="Priority"
        value={draft.priority}
        choices={priorityChoices}
        onChange={(priority) => {
          set({ priority });
        }}
      />
      <ChoiceField
        name="Time"
        value={draft.period}
        choices={periods}
        onChange={(period) => {
          set({ period });
        }}
      />
      {draft.period === 'custom' && (
        <>
          <TimeField
            name="From"
            value={draft.from}
            onChange={(from) => {
              set({ from });
            }}
          />
          <TimeField
            name="To"
            value={draft.to}
            onChange={(to) => {
              set({ to });
            }}
          />
        </>
      )}
      <label>
        Text
        <input
          type="search"
          maxLength={200}
          value={draft.text}
          onChange={(event) => {
            set({ text: event.target.value });
          }}
        />
      </label>
      <Button type="submit" variant="default">
        <Search />
        Show
      </Button>
    </form>
  );
}
