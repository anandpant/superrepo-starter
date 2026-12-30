'use client';

import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { getAccessToken } from '../lib/foundry-auth';
import { isLocalOntology } from '../lib/ontology';
import type { TaskList } from '../server/tasks/task-dao';

const queryKey = ['tasks'];

async function request<T>(path: string, init?: RequestInit): Promise<T> {
  const headers = new Headers();
  if (!isLocalOntology)
    headers.set('x-foundry-access-token', await getAccessToken());
  if (init?.body) headers.set('Content-Type', 'application/json');
  const response = await fetch(`/api/tasks/${path}`, { ...init, headers });
  const body = await response.json();
  if (!response.ok) throw new Error(body.error ?? 'Task request failed.');
  return body.data;
}

export function useTaskService() {
  const client = useQueryClient();
  const refresh = () => client.invalidateQueries({ queryKey });
  const tasks = useQuery({
    queryKey,
    queryFn: () => request<TaskList>(''),
    retry: false,
    refetchInterval: 15000,
  });
  const create = useMutation({
    mutationFn: (title: string) =>
      request('', {
        method: 'POST',
        body: JSON.stringify({ title }),
      }),
    onSuccess: refresh,
  });
  const complete = useMutation({
    mutationFn: (id: string) =>
      request(`${encodeURIComponent(id)}/`, {
        method: 'PATCH',
        body: JSON.stringify({ operation: 'complete' }),
      }),
    onSettled: refresh,
  });
  return { tasks, create, complete };
}
