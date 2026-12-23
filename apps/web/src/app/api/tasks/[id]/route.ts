import { withFoundryRequestContext } from '../../../../server/foundry-request';
import { makeTaskDao } from '../../../../server/tasks/task-dao';

export function PATCH(
  request: Request,
  context: { params: Promise<{ id: string }> },
) {
  return withFoundryRequestContext(request, async (client) => {
    const { id } = await context.params;
    const body = await request.json().catch(() => null);
    if (!id.trim() || body?.operation !== 'complete')
      return Response.json(
        { error: 'Expected a task ID and the complete operation.' },
        { status: 400 },
      );
    const data = await makeTaskDao(client).complete({ id });
    if (data.outcome === 'notFound')
      return Response.json({ error: 'Task not found.' }, { status: 404 });
    if (data.outcome === 'alreadyComplete')
      return Response.json(
        { error: 'Task is already complete.' },
        { status: 409 },
      );
    return Response.json({ data });
  });
}
