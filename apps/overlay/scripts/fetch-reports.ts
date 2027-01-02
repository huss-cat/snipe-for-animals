import { tmpdir } from "node:os";
import { join } from "node:path";
import { argv, env, write } from "bun";
import { array, object, optional, type output, string } from "zod";

const CHANNEL = "https://discord.com/api/v10/channels/1585276236702285944";
const LISTED = 100;

const Field = object({ name: string(), value: string() });
const Attachment = object({ url: string() });

const Embed = object({
  title: string(),
  description: optional(string()),
  fields: array(Field),
});

const Message = object({
  id: string(),
  timestamp: string(),
  embeds: array(Embed),
  attachments: array(Attachment),
});

function withoutMarkdown(text: string) {
  return text
    .replaceAll("```", "")
    .replaceAll(/\\(?<escaped>.)/gu, "$<escaped>")
    .trim();
}

async function read(path: string): Promise<unknown> {
  const { HUSS_BOT_TOKEN: token } = env;
  if (!token) throw new Error("HUSS_BOT_TOKEN is missing from .env.local in the main checkout.");
  const response = await fetch(`${CHANNEL}/${path}`, {
    headers: { authorization: `Bot ${token}` },
  });
  if (!response.ok) throw new Error(`Discord answered ${response.status} for ${path}`);
  return response.json();
}

function contentOf({ id, embeds: [embed], attachments: [attachment] }: output<typeof Message>) {
  if (embed === undefined || attachment === undefined) {
    throw new Error(
      `Discord hides the content of message ${id}. Turn on Message Content Intent for the Huss bot.`,
    );
  }
  return { embed, attachment };
}

async function list() {
  const messages = array(Message).parse(await read(`messages?limit=${LISTED}`));
  const groups = Map.groupBy(messages, (message) => {
    const { title, description = "no message" } = contentOf(message).embed;
    return `${withoutMarkdown(title)}: ${withoutMarkdown(description)}`;
  });
  const largestFirst = [...groups].toSorted(([, left], [, right]) => right.length - left.length);
  for (const [error, reports] of largestFirst) {
    console.log(`\n${reports.length}x ${error}`);
    for (const report of reports) {
      const fields = contentOf(report).embed.fields.map(({ value }) => withoutMarkdown(value));
      console.log(`  ${report.id}  ${report.timestamp.slice(0, 16)}  ${fields.join(", ")}`);
    }
  }
}

async function download(id: string) {
  const { attachment } = contentOf(Message.parse(await read(`messages/${id}`)));
  const response = await fetch(attachment.url);
  if (!response.ok) throw new Error(`Discord answered ${response.status} for the file of ${id}`);
  const path = join(tmpdir(), "huss-reports", `${id}.zip`);
  await write(path, response);
  console.log(path);
}

const ids = argv.slice(2);
const run = ids.length === 0 ? list : async () => Promise.all(ids.map(async (id) => download(id)));
await run();
