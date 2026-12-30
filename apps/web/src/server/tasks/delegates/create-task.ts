import { createTask } from '@ontology/sdk';
import type { Client } from '@osdk/client';

export default async function createTaskWithDefaults(
  input: { title: string },
  client: Client,
) {
  const id = `TASK-${crypto.randomUUID().slice(0, 8)}`;
  await client(createTask).applyAction({
    id,
    title: input.title,
    status: 'To do',
    priority: 'Medium',
  });
  return { id };
}
