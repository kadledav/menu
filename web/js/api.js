// Calls to the server. A failed call throws an ApiError with a message that
// can be shown as it is.

export class ApiError extends Error {}
export class LoginNeeded extends ApiError {}
/** Somebody else, or midnight, was faster: the screen has to be loaded again. */
export class Conflict extends ApiError {}

const ERRORS = { 401: LoginNeeded, 409: Conflict };

/** `body` is sent as JSON, a Blob as it is. */
async function call(method, path, body) {
  const json = body !== undefined && !(body instanceof Blob);
  let response;
  try {
    response = await fetch(`/api${path}`, {
      method,
      headers: json ? { 'Content-Type': 'application/json' } : {},
      body: json ? JSON.stringify(body) : body,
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
/**
 * One request for both pictures: the small one first, its length in the address.
 * `shown` is the version the change was made from, if there was a photo.
 */
export const putPhoto = (meal, shown, { small, large }) =>
  call('PUT', `/meals/${meal}/photo?shown=${shown ?? 'none'}&thumb=${small.size}`, new Blob([small, large]));
export const removePhoto = (meal, shown) => call('DELETE', `/meals/${meal}/photo?shown=${shown ?? 'none'}`);
