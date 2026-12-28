const LATEST_DOWNLOAD = /^\/[^/]+\/[^/]+\/releases\/latest\/download\/(?<file>[^/]+)$/u;
const ASSET = /^\/assets\/(?<file>[^/]+)$/u;

export class FakeGitHub {
  public readonly downloads: string[] = [];
  public down = false;
  private files: Record<string, string> = {};
  private readonly server = Bun.serve({
    hostname: "127.0.0.1",
    port: 0,
    fetch: (request) => this.answer(new URL(request.url)),
  });

  public get url() {
    return `http://127.0.0.1:${this.server.port}`;
  }

  public release(files: Record<string, string>) {
    this.files = files;
  }

  public downloadsOf(file: string) {
    return this.downloads.filter((download) => download === file).length;
  }

  public async stop() {
    await this.server.stop(true);
  }

  private answer(url: URL) {
    if (this.down) return new Response("Unicorn!", { status: 503 });
    const latest = LATEST_DOWNLOAD.exec(url.pathname)?.groups?.file;
    if (latest !== undefined) {
      this.downloads.push(latest);
      if (!(latest in this.files)) return new Response("Not Found", { status: 404 });
      const signed = new URL(`/assets/${latest}?signature=${this.downloads.length}`, url);
      return Response.redirect(signed.href, 302);
    }
    const asset = ASSET.exec(url.pathname)?.groups?.file;
    const body = asset === undefined ? undefined : this.files[asset];
    if (body === undefined) return new Response("Not Found", { status: 404 });
    return new Response(body, {
      headers: {
        "content-type": "application/octet-stream",
        "content-disposition": `attachment; filename=${asset}`,
        "set-cookie": "logged_in=no",
      },
    });
  }
}
