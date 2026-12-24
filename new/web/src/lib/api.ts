export class ApiError extends Error {
  status: number;
  constructor(message: string, status: number) {
    super(message);
    this.status = status;
  }
}

const SENTENCES: Record<number, string> = {
  401: 'This device is not let in.',
  403: 'This device may not do that.',
  409: 'That cannot be done right now.',
  429: 'Too many tries. Wait ten minutes.',
};

/** One call to the program. Refusals carry its own sentence; status 0 means it did not answer. */
export async function call<T>(path: string, method = 'GET', body?: unknown): Promise<T> {
  let res: Response;
  try {
    res = await fetch(`/api/v1${path}`, {
      method,
      headers: body === undefined ? undefined : { 'content-type': 'application/json' },
      body: body === undefined ? undefined : JSON.stringify(body),
      signal: AbortSignal.timeout(20_000),
    });
  } catch {
    throw new ApiError('The PC did not answer.', 0);
  }
  if (res.ok) return (await res.json()) as T;
  const said = await res.json().then(
    (j: { error?: unknown }) => (typeof j.error === 'string' ? j.error : null),
    () => null,
  );
  throw new ApiError(said ?? SENTENCES[res.status] ?? `The PC refused (${res.status}).`, res.status);
}
