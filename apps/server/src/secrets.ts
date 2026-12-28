import { env } from "cloudflare:workers";
import { hex, object, url } from "zod";

const REPORT_KEY_HEX_LENGTH = 64;

const Secrets = object({
  DISCORD_WEBHOOK_URL: url(),
  DISCORD_ERRORS_WEBHOOK_URL: url(),
  DISCORD_LOGS_WEBHOOK_URL: url(),
  REPORT_KEY: hex().length(REPORT_KEY_HEX_LENGTH),
});

export const secrets = Secrets.parse(env);
