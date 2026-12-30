import { withFoundryRequestContext } from '../../../server/foundry-request';
import { makeTaskDao } from '../../../server/tasks/task-dao';

export function GET(request: Request) {
  return withFoundryRequestContext(request, async (client) => {
    const data = await makeTaskDao(client).loadMany();
    return Response.json(
      { data },
      { headers: { 'Cache-Control': 'private, no-store' } },
    );
  });
}

export function POST(request: Request) {
  return withFoundryRequestContext(request, async (client) => {
    const body = await request.json().catch(() => null);
    const title = typeof body?.title === 'string' ? body.title.trim() : '';
    if (!title || title.length > 500)
      return Response.json(
        { error: 'Enter a title of 1 to 500 characters.' },
        { status: 400 },
      );
    const data = await makeTaskDao(client).create({ title });
    return Response.json({ data }, { status: 201 });
  });
}
