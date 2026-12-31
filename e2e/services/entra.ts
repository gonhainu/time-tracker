import { createHash, generateKeyPairSync, randomUUID, sign } from 'node:crypto';
import { once } from 'node:events';
import { createServer } from 'node:http';
import { text } from 'node:stream/consumers';
import { defineService } from 'e2e';

export type EntraUser = { oid: string; name: string };

const base64url = (value: unknown) => Buffer.from(JSON.stringify(value)).toString('base64url');

/**
 * Stands in for Microsoft Entra ID, because its own sign-in needs a person. It answers like the
 * endpoints of a tenant, but signs in whoever the test names without asking.
 */
export const entra = defineService({
  async *start({ signal }) {
    const registration = {
      tenant: randomUUID(),
      clientId: randomUUID(),
      clientSecret: randomUUID(),
    };
    const { privateKey, publicKey } = generateKeyPairSync('rsa', { modulusLength: 2048 });
    /** What the browser brought along, by the code it got for it. */
    const codes = new Map<string, { user: EntraUser; query: URLSearchParams }>();
    let answer: { user: EntraUser } | { error: string } | undefined;
    let nonce: string | undefined;
    let authority = '';

    const server = createServer(async (request, response) => {
      const url = new URL(request.url ?? '/', authority);
      const issuer = `${authority}/${registration.tenant}/v2.0`;
      const json = (status: number, body: unknown) =>
        response
          .writeHead(status, { 'content-type': 'application/json' })
          .end(JSON.stringify(body));

      switch (url.pathname) {
        case `/${registration.tenant}/v2.0/.well-known/openid-configuration`:
          json(200, {
            issuer,
            authorization_endpoint: `${authority}/authorize`,
            token_endpoint: `${authority}/token`,
            jwks_uri: `${authority}/keys`,
            response_types_supported: ['code'],
            subject_types_supported: ['pairwise'],
            id_token_signing_alg_values_supported: ['RS256'],
          });
          return;
        case '/keys':
          json(200, {
            keys: [{ ...publicKey.export({ format: 'jwk' }), kid: 'test', use: 'sig' }],
          });
          return;
        case '/authorize': {
          const back = new URL(url.searchParams.get('redirect_uri') ?? '');
          back.searchParams.set('state', url.searchParams.get('state') ?? '');
          if (!answer) {
            json(500, { error: 'The test did not say who signs in.' });
            return;
          }
          if ('error' in answer) {
            back.searchParams.set('error', answer.error);
          } else {
            const code = randomUUID();
            codes.set(code, { user: answer.user, query: url.searchParams });
            back.searchParams.set('code', code);
          }
          response.writeHead(302, { location: back.href }).end();
          return;
        }
        case '/token': {
          const form = new URLSearchParams(await text(request));
          const login = Buffer.from(
            `${registration.clientId}:${registration.clientSecret}`,
          ).toString('base64');
          const code = form.get('code') ?? '';
          const granted = codes.get(code);
          codes.delete(code);
          const challenge = createHash('sha256')
            .update(form.get('code_verifier') ?? '')
            .digest('base64url');
          if (
            request.headers.authorization !== `Basic ${login}` ||
            granted?.query.get('code_challenge') !== challenge
          ) {
            json(400, { error: 'invalid_grant' });
            return;
          }
          const now = Math.floor(Date.now() / 1000);
          const content = `${base64url({ alg: 'RS256', kid: 'test' })}.${base64url({
            iss: issuer,
            aud: registration.clientId,
            sub: `pairwise-${granted.user.oid}`,
            iat: now,
            exp: now + 3600,
            nonce: nonce ?? granted.query.get('nonce'),
            ...granted.user,
          })}`;
          const signature = sign('sha256', Buffer.from(content), privateKey).toString('base64url');
          json(200, {
            token_type: 'Bearer',
            expires_in: 3600,
            access_token: randomUUID(),
            id_token: `${content}.${signature}`,
          });
          return;
        }
        default:
          json(404, { error: 'not_found' });
      }
    });
    server.listen({ port: 0, host: '127.0.0.1', signal });
    await once(server, 'listening', { signal });
    const address = server.address();
    if (address === null || typeof address === 'string') {
      throw new Error('The stand-in for Entra ID has no TCP address.');
    }
    authority = `http://127.0.0.1:${address.port}`;

    yield {
      env: {
        ENTRA_AUTHORITY: authority,
        ENTRA_TENANT_ID: registration.tenant,
        ENTRA_CLIENT_ID: registration.clientId,
        ENTRA_CLIENT_SECRET: registration.clientSecret,
      },
      /** Chooses what happens at the next sign-ins. */
      answerWith: (next: typeof answer) => {
        answer = next;
        nonce = undefined;
      },
      /** Puts another sign-in's nonce into the ID tokens, as if one were replayed. */
      replayNonce: () => {
        nonce = randomUUID();
      },
    };

    server.closeAllConnections();
    server.close();
    await once(server, 'close');
  },
});
