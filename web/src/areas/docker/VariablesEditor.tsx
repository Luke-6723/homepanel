import { Eye, EyeOff, Plus, Trash2 } from 'lucide-react';
import { useRef, useState } from 'react';
import type { ReactNode } from 'react';

import type { Variable } from './api';
import { Button } from '../../components/ui/button';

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
    <div className="flex flex-[2_1_240px] gap-2 [&>:first-child]:flex-1">
      {isShown && (
        <textarea
          className="resize-y py-2 font-mono text-[13px]"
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
      <Button
        variant="ghost"
        size="icon"
        className="size-9"
        aria-pressed={isShown}
        aria-label={`Show ${label.toLowerCase()}`}
        onClick={() => {
          setIsShown(!isShown);
        }}
      >
        {isShown && <EyeOff />}
        {!isShown && <Eye />}
      </Button>
    </div>
  );
}

function VariableField({ variable, onChange, onRemove }: FieldProps): ReactNode {
  return (
    <li className="flex flex-wrap items-start gap-2 max-sm:border-b max-sm:pb-3">
      <input
        className="flex-[1_1_160px]"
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
      <Button variant="ghost" size="icon" className="size-9" aria-label={`Remove ${variable.name}`} onClick={onRemove}>
        <Trash2 />
      </Button>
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
    <div className="flex flex-col gap-3">
      {variables.length > 0 && (
        <ul className="flex flex-col gap-2" aria-label="Environment values">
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
      <Button ref={addButton} className="self-start" onClick={add}>
        <Plus />
        Add a value
      </Button>
    </div>
  );
}
