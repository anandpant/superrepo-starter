'use client';

import { useState } from 'react';
import { useTaskService } from '../hooks/useTaskService';
import css from './Todos.module.css';

export function Todos() {
  const { tasks, create, complete } = useTaskService();
  const [title, setTitle] = useState('');
  const error = create.error ?? complete.error;

  return (
    <section className={css.stack}>
      <form
        className={css.row}
        onSubmit={(event) => {
          event.preventDefault();
          if (!title.trim() || create.isPending) return;
          if (!complete.isPending) complete.reset();
          create.mutate(title, { onSuccess: () => setTitle('') });
        }}
      >
        <input
          aria-label="New task title"
          placeholder="What needs doing?"
          maxLength={500}
          value={title}
          disabled={create.isPending}
          onChange={(event) => setTitle(event.currentTarget.value)}
        />
        <button type="submit" disabled={!title.trim() || create.isPending}>
          Add task
        </button>
      </form>

      {error && (
        <p role="alert" className={css.error}>
          {error.message}
        </p>
      )}

      {tasks.isLoading ? (
        <p role="status">Loading tasks…</p>
      ) : tasks.error ? (
        <p role="alert" className={css.error}>
          Unable to load tasks: {String(tasks.error)}
        </p>
      ) : (
        <table className={css.table}>
          <thead>
            <tr>
              <th>ID</th>
              <th>Title</th>
              <th>Status</th>
              <th>Priority</th>
              <th />
            </tr>
          </thead>
          <tbody>
            {tasks.data?.length ? (
              tasks.data.map((item) => (
                <tr key={item.id}>
                  <td>{item.id}</td>
                  <td>{item.title}</td>
                  <td>{item.status ?? '-'}</td>
                  <td>{item.priority ?? '-'}</td>
                  <td>
                    <button
                      disabled={
                        complete.isPending || item.status === 'Complete'
                      }
                      onClick={() => {
                        if (!create.isPending) create.reset();
                        complete.mutate(item.id);
                      }}
                    >
                      Mark complete
                    </button>
                  </td>
                </tr>
              ))
            ) : (
              <tr>
                <td colSpan={5}>No tasks yet. Add the first one above.</td>
              </tr>
            )}
          </tbody>
        </table>
      )}
    </section>
  );
}
