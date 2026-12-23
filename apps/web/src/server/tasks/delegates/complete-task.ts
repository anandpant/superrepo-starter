import { task, updateTask } from '@ontology/sdk';
import type { Client } from '@osdk/client';

export default async function completeTask(
  { id }: { id: string },
  client: Client,
) {
  const {
    data: [current],
  } = await client(task).where({ id }).fetchPage({ $pageSize: 1 });
  if (!current) return { id, outcome: 'notFound' } as const;
  if (current.status === 'Complete')
    return { id, outcome: 'alreadyComplete' } as const;
  await client(updateTask).applyAction({
    objectToModifyParameter: current,
    status: 'Complete',
  });
  return { id, outcome: 'completed' } as const;
}
