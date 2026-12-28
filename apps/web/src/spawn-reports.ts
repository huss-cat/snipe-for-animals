import { exports } from "cloudflare:workers";
import { Hono } from "hono";
import { bodyLimit } from "hono/body-limit";
import { defineHandler } from "hono/handler";
import { config } from "./huss.config";
import { signedByHuss } from "./signature";
import { SpawnReport } from "./spawn";

export const spawnReports = new Hono<{ Bindings: Env }>();

spawnReports.post(
  "/",
  bodyLimit({ maxSize: config.report.maxBytes, onError: (context) => context.body(null, 400) }),
  defineHandler({ json: SpawnReport })(signedByHuss, async (context, { json: spawn }) => {
    const ip = context.req.header("cf-connecting-ip") ?? "";
    const outcome = await exports.Spawns.getByName("spawns").report(spawn, ip);
    if (outcome === "first") context.header("x-huss-first", "true");
    return context.body(null, outcome === "rate-limited" ? 429 : 202);
  }),
);
