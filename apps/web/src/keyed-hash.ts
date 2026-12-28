const KEY_NAME = "ip-key";
const KEY_BYTES = 32;

function storedKey(kv: SyncKvStorage) {
  const stored = kv.get<string>(KEY_NAME);
  if (stored !== undefined) return Uint8Array.fromHex(stored);
  const key = crypto.getRandomValues(new Uint8Array(KEY_BYTES));
  kv.put(KEY_NAME, key.toHex());
  return key;
}

export class KeyedHash {
  private readonly key: Promise<CryptoKey>;

  public constructor(kv: SyncKvStorage) {
    this.key = crypto.subtle.importKey(
      "raw",
      storedKey(kv),
      { name: "HMAC", hash: "SHA-256" },
      false,
      ["sign"],
    );
  }

  public async of(text: string) {
    const hash = await crypto.subtle.sign("HMAC", await this.key, new TextEncoder().encode(text));
    return new Uint8Array(hash).toHex();
  }
}
