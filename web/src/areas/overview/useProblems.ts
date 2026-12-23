import { problemsSchema } from '../../lib/schemas';
import type { Problem } from '../../lib/schemas';
import { useLive } from '../../lib/useLive';
import type { Resource } from '../../lib/useResource';

export function useProblems(): Resource<Problem[]> {
  return useLive(problemsSchema, '/metrics/problems/live');
}
