import type { HonoRequest } from "hono";
import { defineMiddleware } from "hono/handler";
import { hash, object, string } from "zod";
import { config } from "./huss.config";
import { secrets } from "./secrets";
import { SECOND } from "./time";

export const DETAILS_HEADER = "x-huss-details";

function isRecent(time: string) {
  return Math.abs(Date.now() - Number(time) * SECOND) <= config.report.maxClockSkew;
}

const SignatureHeaders = object({
  "x-huss-time": string().regex(/^\d+$/u).refine(isRecent),
  "x-huss-signature": hash("sha256"),
});

async function isSignedByHuss(signature: string, time: string, body: Uint8Array) {
  const hmacKey = await crypto.subtle.importKey(
    "raw",
    Uint8Array.fromHex(secrets.REPORT_KEY),
    { name: "HMAC", hash: "SHA-256" },
    false,
    ["verify"],
  );
  const signed = new Uint8Array([...new TextEncoder().encode(`${time}.`), ...body]);
  return crypto.subtle.verify("HMAC", hmacKey, Uint8Array.fromHex(signature), signed);
}

function signedOver(signedPart: (request: HonoRequest) => Promise<Uint8Array> | Uint8Array) {
  return defineMiddleware<{ Bindings: Env }>(async (context, next) => {
    const headers = SignatureHeaders.safeParse(context.req.header());
    if (!headers.success) return context.body(null, 401);
    const { "x-huss-time": time, "x-huss-signature": signature } = headers.data;
    const signed = await signedPart(context.req);
    if (!(await isSignedByHuss(signature, time, signed))) return context.body(null, 401);
    return next();
  });
}

export const signedByHuss = signedOver(
  async (request) => new Uint8Array(await request.arrayBuffer()),
);

export const detailsSignedByHuss = signedOver((request) =>
  new TextEncoder().encode(request.header(DETAILS_HEADER) ?? ""),
);
