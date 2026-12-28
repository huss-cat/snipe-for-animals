import { DurableObject } from "cloudflare:workers";
import { number, object } from "zod";
import { config } from "./huss.config";
import { KeyedHash } from "./keyed-hash";
import { network } from "./network";

const UNEXPECTED_MESSAGE = 1003;
const WENT_SILENT = 4000;

const Attachment = object({ connectedAt: number() });

export class Online extends DurableObject<Env> {
  private readonly senders = new KeyedHash(this.ctx.storage.kv);
  private telling = false;

  public constructor(ctx: DurableObjectState, env: Env) {
    super(ctx, env);
    ctx.setWebSocketAutoResponse(new WebSocketRequestResponsePair("ping", "pong"));
  }

  public override async fetch(request: Request) {
    const tag = await this.senders.of(network(request.headers.get("cf-connecting-ip") ?? ""));
    if (this.openSockets(tag).length >= config.online.connectionsPerIp) {
      return new Response(null, { status: 429 });
    }
    const { 0: app, 1: socket } = new WebSocketPair();
    this.ctx.acceptWebSocket(socket, [tag]);
    socket.serializeAttachment({ connectedAt: Date.now() });
    socket.send(String(this.count()));
    this.countChanged();
    if ((await this.ctx.storage.getAlarm()) === null) await this.sweepLater();
    return new Response(null, { status: 101, webSocket: app });
  }

  public override webSocketMessage(socket: WebSocket) {
    socket.close(UNEXPECTED_MESSAGE, "Huss sends only pings");
    this.countChanged();
  }

  public override webSocketClose(socket: WebSocket) {
    this.countChanged();
    socket.close();
  }

  public override webSocketError() {
    this.countChanged();
  }

  public override async alarm() {
    const silentSince = Date.now() - config.online.silentFor;
    const silent = this.openSockets().filter((socket) => this.lastHeard(socket) < silentSince);
    for (const socket of silent) socket.close(WENT_SILENT, "No ping");
    if (silent.length > 0) this.countChanged();
    if (this.count() > 0) await this.sweepLater();
  }

  private openSockets(tag?: string) {
    return this.ctx.getWebSockets(tag).filter((socket) => socket.readyState === WebSocket.OPEN);
  }

  private count() {
    return this.openSockets().length;
  }

  private lastHeard(socket: WebSocket) {
    const pinged = this.ctx.getWebSocketAutoResponseTimestamp(socket);
    return pinged?.getTime() ?? Attachment.parse(socket.deserializeAttachment()).connectedAt;
  }

  private countChanged() {
    if (this.telling) return;
    this.telling = true;
    setTimeout(() => {
      this.telling = false;
      this.tellEveryone();
    }, config.online.tellAfter);
  }

  private tellEveryone() {
    const count = String(this.count());
    for (const socket of this.openSockets()) socket.send(count);
  }

  private async sweepLater() {
    await this.ctx.storage.setAlarm(Date.now() + config.online.sweepEvery);
  }
}
