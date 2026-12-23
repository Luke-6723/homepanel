import { useRef, useState } from 'react';
import type { ReactNode } from 'react';

import type { Variable } from './api';

export interface EditedVariable extends Variable {
  /** Only for the page, because names can be empty or equal while typing. */
  key: number;
}

interface FieldProps {
  variable: EditedVariable;
  onChange: (variable: EditedVariable) => void;
  onRemove: () => void;
}

function ValueInput({ variable, onChange }: Omit<FieldProps, 'onRemove'>): ReactNode {
  const [isShown, setIsShown] = useState(false);
  const { name, value } = variable;
  const lineCount = value.split('\n').length;
  const label = `Value of ${name}`;
  const isHiddenText = !isShown && lineCount > 1;

  const change = (changed: string): void => {
    onChange({ ...variable, value: changed });
  };

  return (
    <div className="docker-value">
      {isShown && (
        <textarea
          aria-label={label}
          spellCheck={false}
          autoCapitalize="none"
          rows={lineCount}
          value={value}
          onChange={(event) => {
            change(event.target.value);
          }}
        />
      )}
      {isHiddenText && (
        <input aria-label={label} readOnly value={`Hidden, ${String(lineCount)} lines`} />
      )}
      {!isShown && !isHiddenText && (
        <input
          type="password"
          autoComplete="off"
          aria-label={label}
          value={value}
          onChange={(event) => {
            change(event.target.value);
          }}
        />
      )}
      <button
        type="button"
        aria-pressed={isShown}
        aria-label={`Show ${label.toLowerCase()}`}
        onClick={() => {
          setIsShown(!isShown);
        }}
      >
        Show
      </button>
    </div>
  );
}

function VariableField({ variable, onChange, onRemove }: FieldProps): ReactNode {
  return (
    <li>
      <input
        aria-label="Name"
        placeholder="NAME"
        autoComplete="off"
        autoCapitalize="none"
        spellCheck={false}
        required
        value={variable.name}
        onChange={(event) => {
          onChange({ ...variable, name: event.target.value });
        }}
      />
      <ValueInput variable={variable} onChange={onChange} />
      <button type="button" aria-label={`Remove ${variable.name}`} onClick={onRemove}>
        Remove
      </button>
    </li>
  );
}

export function toEdited(variables: Variable[]): EditedVariable[] {
  return variables.map((variable, key) => ({ ...variable, key }));
}

export function fromEdited(variables: EditedVariable[]): Variable[] {
  return variables.map(({ name, value }) => ({ name, value }));
}

interface VariablesEditorProps {
  variables: EditedVariable[];
  onChange: (variables: EditedVariable[]) => void;
}

export function VariablesEditor({ variables, onChange }: VariablesEditorProps): ReactNode {
  const nextKey = useRef(variables.length);
  const addButton = useRef<HTMLButtonElement>(null);

  const add = (): void => {
    onChange([...variables, { key: nextKey.current, name: '', value: '' }]);
    nextKey.current += 1;
  };

  return (
    <div className="docker-section">
      {variables.length > 0 && (
        <ul className="docker-variables" aria-label="Environment values">
          {variables.map((variable) => (
            <VariableField
              key={variable.key}
              variable={variable}
              onChange={(changed) => {
                onChange(
                  variables.map((other) => {
                    if (other.key === changed.key) {
                      return changed;
                    }
                    return other;
                  }),
                );
              }}
              onRemove={() => {
                onChange(variables.filter((other) => other.key !== variable.key));
                addButton.current?.focus();
              }}
            />
          ))}
        </ul>
      )}
      <button ref={addButton} type="button" className="fit" onClick={add}>
        Add a value
      </button>
    </div>
  );
}
