import type { Client } from '@osdk/client';
import listTasks from './delegates/list-tasks';
import createTask from './delegates/create-task';
import completeTask from './delegates/complete-task';

export function makeTaskDao(client: Client) {
  return {
    loadMany: () => listTasks(client),
    create: (input: { title: string }) => createTask(input, client),
    complete: (input: { id: string }) => completeTask(input, client),
  };
}

export type TaskList = Awaited<ReturnType<typeof listTasks>>;
