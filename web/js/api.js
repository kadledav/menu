// Calls to the server. A failed call throws an ApiError with a message that
// can be shown as it is.

export class ApiError extends Error {}
export class LoginNeeded extends ApiError {}
/** Somebody else, or midnight, was faster: the screen has to be loaded again. */
export class Conflict extends ApiError {}
/** No answer, or one that is not from this app: a proxy or a network with a login. */
export class Unreachable extends ApiError {
  constructor() {
    super('Server neodpovídá. Zkontrolujte připojení a zkuste to znovu.');
  }
}
/** This page does not fit the server any more. */
export class Outdated extends ApiError {}
/** The server itself is in trouble; the same may work later. */
export class Trouble extends ApiError {}

const ERRORS = { 401: LoginNeeded, 409: Conflict, 426: Outdated };

/** To be raised with the one in `http.rs`. */
const API_VERSION = '5';
/** How long to wait for an answer. A photo takes its time on a slow line. */
const TIMEOUT_MS = 12_000;
const PHOTO_TIMEOUT_MS = 60_000;

let onVersion = () => {};

/**
 * `listener` gets the version of the frontend the server has, with every answer;
 * null when the server did not say.
 */
export function watchVersion(listener) {
  onVersion = listener;
}

let running = 0;
let saving = 0;

/** Is something being asked or saved right now? */
export const isBusy = () => running > 0;

/** Is something being changed? */
export const isSaving = () => saving > 0;

/** `body` is sent as JSON, a Blob as it is. */
async function call(method, path, body, timeout = TIMEOUT_MS) {
  const json = body !== undefined && !(body instanceof Blob);
  const abort = new AbortController();
  const timer = setTimeout(() => abort.abort(), timeout);
  let response;
  let data;
  const isChange = method !== 'GET';
  running += 1;
  saving += isChange;
  try {
    response = await fetch(`/api${path}`, {
      method,
      headers: { 'Menu-Api': API_VERSION, ...(json && { 'Content-Type': 'application/json' }) },
      body: json ? JSON.stringify(body) : body,
      signal: abort.signal,
    });
    if (!isOurs(response)) throw new Unreachable();
    // The timer runs until the whole answer is here.
    data = response.status === 204 ? null : await read(response);
  } catch {
    throw new Unreachable();
  } finally {
    clearTimeout(timer);
    running -= 1;
    saving -= isChange;
  }
  if (response.ok) return data;
  const message = data?.message ?? `Server odmítl požadavek (${response.status}).`;
  const kind = ERRORS[response.status] ?? (response.status >= 500 ? Trouble : ApiError);
  throw new kind(message);
}

/**
 * Is the answer from this app? It says its version. One before 0.4 does not, and
 * neither does a proxy, so both can only be suspected of it.
 */
function isOurs(response) {
  const version = response.headers.get('Menu-Version');
  const isJson = response.headers.get('Content-Type')?.startsWith('application/json');
  if (version || isJson) onVersion(version);
  return Boolean(version || (isJson && response.ok));
}

/** An error may come without a message; an answer that breaks off is none. */
const read = (response) => (response.ok ? response.json() : response.json().catch(() => null));

export const get = (path, timeout) => call('GET', path, undefined, timeout);
export const post = (path, body, timeout) => call('POST', path, body, timeout);
export const put = (path, body) => call('PUT', path, body);
export const remove = (path) => call('DELETE', path);
/**
 * One request for both pictures: the small one first, its length in the address.
 * `shown` is the version the change was made from, if there was a photo.
 */
export const putPhoto = (meal, shown, { small, large }) => call(
  'PUT', `/meals/${meal}/photo?shown=${shown ?? 'none'}&thumb=${small.size}`, new Blob([small, large]), PHOTO_TIMEOUT_MS);
/**
 * A photo as a file, by the address of its image. It mostly comes from the memory of the
 * phone, so it says nothing about the version of the server.
 */
export async function getPhoto(address) {
  try {
    const response = await fetch(address, { signal: AbortSignal.timeout(PHOTO_TIMEOUT_MS) });
    if (response.ok && response.headers.get('Content-Type') === 'image/jpeg') return await response.blob();
  } catch {
    // The same as no answer.
  }
  throw new Unreachable();
}
export const removePhoto = (meal, shown) => call('DELETE', `/meals/${meal}/photo?shown=${shown ?? 'none'}`);
