import { createClient, PalantirApiError, type Client } from '@osdk/client';
import { isLocalOntology } from '../lib/ontology';

function requestClient(request: Request) {
  if (isLocalOntology) {
    const url = process.env.LOCAL_ONTOLOGY_URL;
    if (!url) throw new Error('Local ontology is unavailable');
    return createClient(
      url,
      'ri.ontology.main.ontology.0',
      async () => 'local-dev-token',
    );
  }

  const token = request.headers.get('x-foundry-access-token');
  if (!token) return;
  const url = new URL(process.env.NEXT_PUBLIC_FOUNDRY_STACK_URL ?? '');
  const rid = process.env.NEXT_PUBLIC_ONTOLOGY_RID;
  if (
    url.protocol !== 'https:' ||
    !rid ||
    !/^ri\.ontology\.[^.]+\.ontology\.[\w-]+$/.test(rid)
  )
    throw new Error('Invalid Foundry configuration');
  return createClient(url.origin, rid, async () => token);
}

export async function withFoundryRequestContext(
  request: Request,
  handle: (client: Client) => Promise<Response>,
) {
  try {
    const client = requestClient(request);
    if (!client)
      return Response.json({ error: 'Sign in to Foundry.' }, { status: 401 });
    return await handle(client);
  } catch (error) {
    if (error instanceof PalantirApiError) {
      if (error.statusCode === 401 || error.statusCode === 403)
        return Response.json(
          { error: 'Foundry denied access.' },
          { status: error.statusCode },
        );
    }
    return Response.json(
      { error: 'Unable to access the ontology.' },
      { status: 500 },
    );
  }
}
