import { useState } from 'react';
import type { ReactNode } from 'react';

import { FormCard } from '../../components/FormCard';
import { saveRules } from './api';
import type { Rules, Setup, Thresholds } from './api';
import { useAction } from './useAction';

interface Limit {
  key: keyof Thresholds;
  name: string;
  min: number;
  max: number;
}

interface Rule {
  key: keyof Rules;
  name: string;
  limits: Limit[];
}

const rules: Rule[] = [
  { key: 'disk_health', name: 'A disk has a health problem, or a disk or pool is not mounted', limits: [] },
  {
    key: 'disk_space',
    name: 'A disk is almost full',
    limits: [{ key: 'disk_used_percent', name: 'Limit in % used', min: 50, max: 99 }],
  },
  {
    key: 'temperature',
    name: 'Something is too hot',
    limits: [
      { key: 'disk_celsius', name: 'Hard disks, limit in °C', min: 30, max: 80 },
      { key: 'ssd_celsius', name: 'SSDs, limit in °C', min: 30, max: 80 },
      { key: 'processor_celsius', name: 'Processor, limit in °C', min: 50, max: 110 },
    ],
  },
  { key: 'failed_units', name: 'A service fails', limits: [] },
  { key: 'stopped_containers', name: 'A container stops', limits: [] },
  { key: 'security_updates', name: 'Security updates are available', limits: [] },
  { key: 'new_address', name: 'Somebody signs in from a new address', limits: [] },
];

function toText(thresholds: Thresholds): Record<keyof Thresholds, string> {
  return {
    disk_used_percent: String(thresholds.disk_used_percent),
    disk_celsius: String(thresholds.disk_celsius),
    ssd_celsius: String(thresholds.ssd_celsius),
    processor_celsius: String(thresholds.processor_celsius),
  };
}

export function RulesForm({ setup, onChanged }: { setup: Setup; onChanged: () => void }): ReactNode {
  const [chosen, setChosen] = useState(setup.rules);
  const [limits, setLimits] = useState(() => toText(setup.thresholds));
  const action = useAction(onChanged);

  const save = (): void => {
    const thresholds = {
      disk_used_percent: Number(limits.disk_used_percent),
      disk_celsius: Number(limits.disk_celsius),
      ssd_celsius: Number(limits.ssd_celsius),
      processor_celsius: Number(limits.processor_celsius),
    };
    action.run(() => saveRules(chosen, thresholds), 'Saved');
  };

  return (
    <FormCard
      title="Send an alert when"
      action="Save"
      error={action.error}
      isBusy={action.isBusy}
      status={action.message}
      onSubmit={save}
    >
      <div role="group" aria-label="Send an alert when">
        {rules.map((rule) => (
          <div key={rule.key}>
            <label className="choice">
              <input
                type="checkbox"
                name={rule.key}
                checked={chosen[rule.key]}
                onChange={(event) => {
                  setChosen({ ...chosen, [rule.key]: event.target.checked });
                  action.clear();
                }}
              />
              {rule.name}
            </label>
            {rule.limits.map((limit) => (
              <label key={limit.key} className="mb-2 ml-7.5 flex-row items-center justify-between gap-3 font-normal">
                {limit.name}
                <input
                  className="w-23"
                  type="number"
                  inputMode="numeric"
                  name={limit.key}
                  min={limit.min}
                  max={limit.max}
                  step={1}
                  required
                  value={limits[limit.key]}
                  onChange={(event) => {
                    setLimits({ ...limits, [limit.key]: event.target.value });
                    action.clear();
                  }}
                />
              </label>
            ))}
          </div>
        ))}
      </div>
      <p className="text-sm text-muted-foreground">
        You get one message when a problem starts and one when it ends. Overview uses the same
        limits, also for alerts that are off.
      </p>
    </FormCard>
  );
}
