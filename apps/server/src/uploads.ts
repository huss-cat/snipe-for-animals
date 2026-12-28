import { exports } from "cloudflare:workers";
import { Hono } from "hono";
import { bodyLimit } from "hono/body-limit";
import { literal, nullable, object, type output, string } from "zod";
import { Discord } from "./discord";
import { config } from "./huss.config";
import { secrets } from "./secrets";
import { DETAILS_HEADER, detailsSignedByHuss } from "./signature";

const Kind = literal(["errors", "spawns"]);

export type UploadKind = output<typeof Kind>;

const ShortText = string().max(config.uploads.maxShortTextLength);

const Details = object({
  message: string().max(config.uploads.maxMessageLength),
  feature: nullable(ShortText),
  huss: ShortText,
  windows: nullable(ShortText),
  roblox: nullable(ShortText),
});

export type UploadDetails = output<typeof Details>;

const MAX_FILE_NAME_LENGTH = 80;

type UploadOutcome = "posted" | "limited" | "refused" | "failed";

const errors = new Discord(secrets.DISCORD_ERRORS_WEBHOOK_URL);
const logs = new Discord(secrets.DISCORD_LOGS_WEBHOOK_URL);

const posts = {
  errors: { discord: errors, title: "Error" },
  spawns: { discord: logs, title: "Spawn" },
} as const satisfies Record<UploadKind, unknown>;

const MARKDOWN = /[\\*_~`|>#\-[\]()<@:]/gu;

function plain(text: string) {
  return text.replaceAll(MARKDOWN, String.raw`\$&`);
}

function codeBlock(text: string) {
  return `\`\`\`\n${text.replaceAll("`", "'")}\n\`\`\``;
}

function fileNameFor(kind: UploadKind, { feature, message }: UploadDetails) {
  if (kind === "spawns") return "spawn.jpg";
  const words =
    `${feature ?? "huss"} ${message}`
      .toLowerCase()
      .replaceAll("'", "")
      .match(/[a-z0-9]+/gu) ?? [];
  return `${words.join("-").slice(0, MAX_FILE_NAME_LENGTH)}.zip`;
}

function formFor(kind: UploadKind, details: UploadDetails, file: Blob) {
  const { title } = posts[kind];
  const fileName = fileNameFor(kind, details);
  const fields = [
    { name: "Huss", value: details.huss },
    { name: "Windows", value: details.windows },
    { name: "Roblox window", value: details.roblox },
  ];
  const message = {
    embeds: [
      {
        title: details.feature === null ? title : `${title}: ${plain(details.feature)}`,
        description: details.message === "" ? undefined : codeBlock(details.message),
        fields: fields.flatMap(({ name, value }) =>
          value === null ? [] : [{ name, value: plain(value), inline: true }],
        ),
        image: kind === "spawns" ? { url: `attachment://${fileName}` } : undefined,
      },
    ],
    allowed_mentions: { parse: [] },
  };
  const form = new FormData();
  form.append("payload_json", JSON.stringify(message));
  form.append("files[0]", file, fileName);
  return form;
}

async function postUpload(
  kind: UploadKind,
  details: UploadDetails,
  file: Blob,
  ip: string,
): Promise<UploadOutcome> {
  const limits = exports.UploadLimits.getByName("upload-limits");
  const claimed = await limits.claim(kind, details, ip);
  if (claimed === undefined) return "limited";
  const { result } = await posts[kind].discord.upload(formFor(kind, details, file));
  if (result === "posted") return "posted";
  await limits.release(claimed);
  return result === "refused" ? "refused" : "failed";
}

const statuses = {
  posted: 202,
  limited: 429,
  refused: 400,
  failed: 502,
} as const satisfies Record<UploadOutcome, number>;

function uploadDetails(header: string) {
  try {
    const json = new TextDecoder().decode(Uint8Array.fromBase64(header));
    return Details.safeParse(JSON.parse(json)).data;
  } catch {
    return undefined;
  }
}

export const uploads = new Hono<{ Bindings: Env }>();

uploads.post(
  "/:kind",
  detailsSignedByHuss,
  bodyLimit({ maxSize: config.uploads.maxBytes, onError: (context) => context.body(null, 400) }),
  async (context) => {
    const kind = Kind.safeParse(context.req.param("kind"));
    if (!kind.success) return context.notFound();
    const details = uploadDetails(context.req.header(DETAILS_HEADER) ?? "");
    if (details === undefined) return context.body(null, 400);
    const file = await context.req.blob();
    const ip = context.req.header("cf-connecting-ip") ?? "";
    const outcome = await postUpload(kind.data, details, file, ip);
    return context.body(null, statuses[outcome]);
  },
);
