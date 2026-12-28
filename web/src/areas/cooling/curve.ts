import type { CurvePoint, Limits } from './api';

/** What the chart shows. Higher and lower temperatures are drawn at its edges. */
export const CHART_FROM_CELSIUS = 20;
export const CHART_TO_CELSIUS = 100;

export function toShare(celsius: number): number {
  const share = (celsius - CHART_FROM_CELSIUS) / (CHART_TO_CELSIUS - CHART_FROM_CELSIUS);

  return Math.min(Math.max(share, 0), 1);
}

function clamp(value: number, lowest: number, highest: number): number {
  return Math.min(Math.max(Math.round(value), lowest), highest);
}

/** Moves one point, but never past its neighbours. The last one stays at full speed. */
export function movePoint(
  curve: CurvePoint[],
  index: number,
  target: CurvePoint,
  limits: Limits,
): CurvePoint[] {
  const before = curve[index - 1];
  const after = curve[index + 1];
  const lowestCelsius = (before?.celsius ?? limits.min_celsius - 1) + 1;
  const highestCelsius = (after?.celsius ?? limits.max_celsius + 1) - 1;
  let lowestPercent = before?.percent ?? limits.min_percent;
  if (after === undefined) {
    lowestPercent = 100;
  }
  const moved = {
    celsius: clamp(target.celsius, lowestCelsius, highestCelsius),
    percent: clamp(target.percent, lowestPercent, after?.percent ?? 100),
  };

  return curve.map((point, position) => {
    if (position === index) {
      return moved;
    }
    return point;
  });
}

/**
 * The curve with its flat ends, from one edge of the chart to the other. A fan that
 * stops when it is cool stands still up to the first point.
 */
export function withEnds(curve: CurvePoint[], stopsWhenCool = false): CurvePoint[] {
  const first = curve[0];
  const last = curve.at(-1);
  if (first === undefined || last === undefined) {
    return [];
  }

  let start = [{ celsius: CHART_FROM_CELSIUS, percent: first.percent }];
  if (stopsWhenCool) {
    start = [
      { celsius: CHART_FROM_CELSIUS, percent: 0 },
      { celsius: first.celsius, percent: 0 },
    ];
  }

  return [
    ...start,
    ...curve,
    { celsius: CHART_TO_CELSIUS, percent: last.percent },
  ];
}

export function percentAt(curve: CurvePoint[], celsius: number): number {
  let below: CurvePoint | undefined;
  for (const point of curve) {
    if (celsius <= point.celsius) {
      if (below === undefined) {
        return point.percent;
      }
      const share = (celsius - below.celsius) / (point.celsius - below.celsius);
      return below.percent + (point.percent - below.percent) * share;
    }
    below = point;
  }

  return below?.percent ?? 100;
}
