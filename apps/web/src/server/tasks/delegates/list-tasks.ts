import { task } from '@ontology/sdk';
import type { Client } from '@osdk/client';

export default async function listTasks(client: Client) {
  const rows = client(task).asyncIter();
  const tasks = [];
  for await (const { id, title, status, priority } of rows) {
    tasks.push({ id, title, status, priority });
  }
  return tasks;
}
