'use client';

import { createPublicOauthClient } from '@osdk/oauth';

const SCOPES = ['api:use-ontologies-read', 'api:use-ontologies-write'];

function getFoundryConfig() {
  if (typeof window === 'undefined')
    throw new Error('Foundry public auth requires a browser.');
  const clientId = process.env.NEXT_PUBLIC_OSDK_CLIENT_ID;
  const foundryUrl = process.env.NEXT_PUBLIC_FOUNDRY_STACK_URL;
  const redirectUrl =
    process.env.NEXT_PUBLIC_REDIRECT_URL ??
    window.location.origin + '/auth/callback/';
  if (!clientId || !foundryUrl)
    throw new Error(
      'Set NEXT_PUBLIC_OSDK_CLIENT_ID and NEXT_PUBLIC_FOUNDRY_STACK_URL in apps/web/.env.local.',
    );
  const stack = new URL(foundryUrl);
  const redirect = new URL(redirectUrl);
  for (const url of [stack, redirect]) {
    const localhost =
      url.protocol === 'http:' &&
      ['localhost', '127.0.0.1'].includes(url.hostname);
    if (url.protocol !== 'https:' && !localhost)
      throw new Error(
        'Foundry authentication requires HTTPS except on localhost.',
      );
  }
  return { clientId, foundryUrl: stack.origin, redirectUrl: redirect.href };
}

let authClient: ReturnType<typeof createPublicOauthClient> | undefined;

/** Signs in on first call (redirecting to Foundry), then returns fresh tokens. */
export async function getAccessToken(): Promise<string> {
  if (!authClient) {
    const { clientId, foundryUrl, redirectUrl } = getFoundryConfig();
    authClient = createPublicOauthClient(clientId, foundryUrl, redirectUrl, {
      scopes: SCOPES,
    });
  }
  const token = await authClient();
  if (!token) throw new Error('Foundry OAuth did not return an access token.');
  return token;
}
