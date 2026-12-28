import { exports } from "cloudflare:workers";
import { Hono } from "hono";
import { cors } from "hono/cors";
import { methodNotAllowed } from "hono/method-not-allowed";
import { config } from "./huss.config";
import { signedByHuss } from "./signature";
import { spawnReports } from "./spawn-reports";
import { SECOND } from "./time";
import { uploads } from "./uploads";

export { Online, Spawns, UploadLimits } from "./durable-objects";

const BAD_GATEWAY = 502;

const app = new Hono<{ Bindings: Env }>();

app.use(methodNotAllowed({ app }));

app.route("/spawns", spawnReports);
app.route("/uploads", uploads);

app.get("/online", signedByHuss, async (context) => {
  if (context.req.header("upgrade") !== "websocket") return context.body(null, 426);
  return exports.Online.getByName("online").fetch(context.req.raw);
});

async function newestManifest(requestUrl: string, manifest: string) {
  const cacheKey = new URL(`/updates/${manifest}`, requestUrl);
  const cached = await caches.default.match(cacheKey);
  if (cached !== undefined) return cached;
  const release = await fetch(`${config.updates.latestRelease}/${manifest}`);
  if (release.status === 404) return new Response(null, { status: 404 });
  if (!release.ok) return new Response(null, { status: BAD_GATEWAY });
  const fresh = new Response(release.body, {
    headers: {
      "content-type": "application/json",
      "cache-control": `s-maxage=${config.updates.cacheFor / SECOND}`,
    },
  });
  await caches.default.put(cacheKey, fresh.clone());
  return fresh;
}

for (const manifest of ["latest.json", "notifier-latest.json"]) {
  app.get(`/updates/${manifest}`, cors(), async (context) =>
    newestManifest(context.req.url, manifest),
  );
}

export default app;
