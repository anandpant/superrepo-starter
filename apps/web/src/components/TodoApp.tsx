'use client';

import { Providers } from './Providers';
import { Todos } from './Todos';
import { isLocalOntology } from '../lib/ontology';

export function TodoApp() {
  return (
    <main>
      <h1>Tasks</h1>
      <p>
        {isLocalOntology
          ? 'Local ontology: changes stay on this computer.'
          : 'Deployed ontology: changes are written to Foundry.'}
      </p>
      <Providers>
        <Todos />
      </Providers>
    </main>
  );
}
