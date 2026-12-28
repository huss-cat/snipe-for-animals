import { object, string, unknown } from "zod";
import { eventually } from "./eventually";

export interface Attempt {
  at: number;
  path: string;
  status: number;
  content: string;
  allowedMentions: unknown;
  fileName?: string;
}

type Responder = (previousAttempts: number) => Response | undefined;

const WebhookBody = object({ content: string(), allowed_mentions: unknown() });
const UploadPayload = object({ allowed_mentions: unknown() });

async function bodyOf(request: Request) {
  if (request.headers.get("content-type")?.startsWith("multipart/form-data") !== true) {
    return WebhookBody.parse(await request.json());
  }
  // eslint-disable-next-line @typescript-eslint/no-deprecated -- Bun parses multipart bodies itself; the warning is about Node.
  const form = await request.formData();
  const payload = string().parse(form.get("payload_json"));
  const file = form.get("files[0]");
  return {
    content: payload,
    allowed_mentions: UploadPayload.parse(JSON.parse(payload)).allowed_mentions,
    fileName: file instanceof File ? file.name : undefined,
  };
}

export class FakeDiscord {
  public readonly attempts: Attempt[] = [];
  private readonly responders = new Map<string, Responder>();
  private readonly server = Bun.serve({
    hostname: "127.0.0.1",
    port: 0,
    fetch: async (request) => this.answer(request),
  });

  public get webhookUrl() {
    return `http://127.0.0.1:${this.server.port}/api/webhooks/1234/fake-webhook-token`;
  }

  public respondTo(animal: string, responder: Responder) {
    this.responders.set(animal, responder);
  }

  public attemptsFor(animal: string) {
    return this.attempts.filter((attempt) => attempt.content.includes(animal));
  }

  public async delivery(animal: string) {
    return eventually(() => this.attemptsFor(animal).find((attempt) => attempt.status === 200));
  }

  public async stop() {
    await this.server.stop(true);
  }

  private responderFor(content: string) {
    for (const [animal, responder] of this.responders) {
      if (content.includes(animal)) return responder;
    }
    return undefined;
  }

  private async answer(request: Request) {
    const body = await bodyOf(request);
    const previousAttempts = this.attempts.filter(
      (attempt) => attempt.content === body.content,
    ).length;
    const response =
      this.responderFor(body.content)?.(previousAttempts) ??
      Response.json({ id: String(this.attempts.length) });
    this.attempts.push({
      at: Date.now(),
      path: new URL(request.url).pathname,
      status: response.status,
      content: body.content,
      allowedMentions: body.allowed_mentions,
      fileName: "fileName" in body ? body.fileName : undefined,
    });
    return response;
  }
}
