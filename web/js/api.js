// Calls to the server. A failed call throws an ApiError with a message that
// can be shown as it is.

export class ApiError extends Error {}
export class LoginNeeded extends ApiError {}
/** Somebody else, or midnight, was faster: the screen has to be loaded again. */
export class Conflict extends ApiError {}

const ERRORS = { 401: LoginNeeded, 409: Conflict };

async function call(method, path, body) {
  let response;
  try {
    response = await fetch(`/api${path}`, {
      method,
      headers: body === undefined ? {} : { 'Content-Type': 'application/json' },
      body: body === undefined ? undefined : JSON.stringify(body),
    });
  } catch {
    throw new ApiError('Server neodpovídá. Zkontroluj připojení a zkus to znovu.');
  }
  if (response.status === 204) return null;
  const data = await response.json().catch(() => null);
  if (response.ok) return data;
  const message = data?.message ?? `Server odmítl požadavek (${response.status}).`;
  throw new (ERRORS[response.status] ?? ApiError)(message);
}

export const get = (path) => call('GET', path);
export const post = (path, body) => call('POST', path, body);
export const put = (path, body) => call('PUT', path, body);
export const remove = (path) => call('DELETE', path);
