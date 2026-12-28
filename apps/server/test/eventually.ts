const POLL_INTERVAL_MS = 10;
const TIMEOUT_MS = 60_000;

export async function eventually<Value>(
  find: () => Value | undefined,
  deadline = Date.now() + TIMEOUT_MS,
): Promise<Value> {
  const value = find();
  if (value !== undefined) return value;
  if (Date.now() > deadline) throw new Error(`Nothing found within ${TIMEOUT_MS} ms`);
  await Bun.sleep(POLL_INTERVAL_MS);
  return eventually(find, deadline);
}
