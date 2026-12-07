import { DurableObject } from "cloudflare:workers";

export interface ListenRoomState {
  code: string;
  host_name: string;
  host_uid: string;
  track_id: string;
  track_title: string;
  track_artist: string;
  artwork_url?: string | null;
  duration_sec: number;
  position_sec: number;
  is_playing: boolean;
  updated_epoch_ms: number;
}

export interface Env {
  ROOMS: DurableObjectNamespace<ListenRoom>;
}

const CORS_HEADERS: Record<string, string> = {
  "Access-Control-Allow-Origin": "*",
  "Access-Control-Allow-Methods": "GET, POST, DELETE, OPTIONS",
  "Access-Control-Allow-Headers": "Content-Type, Authorization",
};

function jsonResponse(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: {
      "Content-Type": "application/json",
      ...CORS_HEADERS,
    },
  });
}

function normalizeCode(raw: string): string {
  return raw
    .trim()
    .toUpperCase()
    .replace(/[^A-Z0-9]/g, "")
    .slice(0, 12);
}

function generateCode(): string {
  const chars = "ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
  const bytes = new Uint8Array(6);
  crypto.getRandomValues(bytes);
  let out = "";
  for (let i = 0; i < 6; i++) {
    out += chars[bytes[i] % chars.length];
  }
  return out;
}

export class ListenRoom extends DurableObject<Env> {
  private room: ListenRoomState | null = null;
  private ended = false;

  constructor(ctx: DurableObjectState, env: Env) {
    super(ctx, env);
    this.ctx.blockConcurrencyWhile(async () => {
      const stored = await this.ctx.storage.get<ListenRoomState>("room");
      const isEnded = await this.ctx.storage.get<boolean>("ended");
      this.room = stored ?? null;
      this.ended = isEnded === true;
    });
  }

  private broadcast(payload: unknown, exclude?: WebSocket) {
    const raw = JSON.stringify(payload);
    for (const sock of this.ctx.getWebSockets()) {
      if (exclude && sock === exclude) continue;
      try {
        sock.send(raw);
      } catch {
        try {
          sock.close(1011, "send_failed");
        } catch {}
      }
    }
  }

  async fetch(request: Request): Promise<Response> {
    const url = new URL(request.url);
    const path = url.pathname;

    if (request.method === "POST" && path.endsWith("/create")) {
      const incoming = (await request.json()) as Partial<ListenRoomState>;
      const code = normalizeCode(incoming.code || "") || generateCode();
      const created: ListenRoomState = {
        code,
        host_name: String(incoming.host_name || "Host"),
        host_uid: String(incoming.host_uid || ""),
        track_id: String(incoming.track_id || ""),
        track_title: String(incoming.track_title || ""),
        track_artist: String(incoming.track_artist || ""),
        artwork_url: incoming.artwork_url ?? null,
        duration_sec: Number(incoming.duration_sec || 0),
        position_sec: Number(incoming.position_sec || 0),
        is_playing: Boolean(incoming.is_playing),
        updated_epoch_ms: Date.now(),
      };
      this.room = created;
      this.ended = false;
      await this.ctx.storage.put("room", created);
      await this.ctx.storage.delete("ended");
      return jsonResponse(created, 201);
    }

    if (request.method === "GET" && path.endsWith("/state")) {
      if (!this.room || this.ended) {
        return jsonResponse({ error: "Room not found or ended." }, 404);
      }
      return jsonResponse(this.room, 200);
    }

    if (request.method === "POST" && path.endsWith("/event")) {
      if (!this.room || this.ended) {
        return jsonResponse({ error: "Room not found or ended." }, 404);
      }
      const body = (await request.json()) as {
        event?: string;
        room?: Partial<ListenRoomState>;
      };
      const patch = body.room ?? {};
      this.room = {
        ...this.room,
        track_id: patch.track_id ?? this.room.track_id,
        track_title: patch.track_title ?? this.room.track_title,
        track_artist: patch.track_artist ?? this.room.track_artist,
        artwork_url: patch.artwork_url !== undefined ? patch.artwork_url : this.room.artwork_url,
        duration_sec: patch.duration_sec ?? this.room.duration_sec,
        position_sec: patch.position_sec ?? this.room.position_sec,
        is_playing: patch.is_playing ?? this.room.is_playing,
        updated_epoch_ms: Date.now(),
      };
      await this.ctx.storage.put("room", this.room);
      this.broadcast({
        type: "event",
        event: body.event || "state",
        room: this.room,
      });
      return jsonResponse({ ok: true, room: this.room }, 200);
    }

    if (request.method === "DELETE" && path.endsWith("/end")) {
      this.ended = true;
      this.room = null;
      await this.ctx.storage.put("ended", true);
      await this.ctx.storage.delete("room");
      this.broadcast({ type: "ended", reason: "host_left" });
      for (const sock of this.ctx.getWebSockets()) {
        try {
          sock.close(1000, "room_ended");
        } catch {}
      }
      return jsonResponse({ ok: true }, 200);
    }

    if (request.headers.get("Upgrade")?.toLowerCase() === "websocket") {
      const role = url.searchParams.get("role") === "host" ? "host" : "listener";
      if (role === "listener" && (!this.room || this.ended)) {
        return jsonResponse({ error: "Room not found or ended." }, 404);
      }
      const pair = new WebSocketPair();
      const [client, server] = Object.values(pair);
      this.ctx.acceptWebSocket(server, [role]);
      if (this.room && !this.ended) {
        server.send(JSON.stringify({ type: "state", room: this.room }));
      }
      return new Response(null, { status: 101, webSocket: client });
    }

    return jsonResponse({ error: "Not found" }, 404);
  }

  async webSocketMessage(ws: WebSocket, raw: string | ArrayBuffer) {
    const text = typeof raw === "string" ? raw : new TextDecoder().decode(raw);
    let msg: { type?: string; event?: string; room?: Partial<ListenRoomState> };
    try {
      msg = JSON.parse(text);
    } catch {
      return;
    }
    if (msg.type === "ping") {
      try {
        ws.send(JSON.stringify({ type: "pong", t: Date.now() }));
      } catch {}
      return;
    }
    if (msg.type === "leave_host") {
      this.ended = true;
      this.room = null;
      await this.ctx.storage.put("ended", true);
      await this.ctx.storage.delete("room");
      this.broadcast({ type: "ended", reason: "host_left" }, ws);
      for (const sock of this.ctx.getWebSockets()) {
        if (sock !== ws) {
          try {
            sock.close(1000, "room_ended");
          } catch {}
        }
      }
      return;
    }
    if (msg.type === "event" && msg.room && this.room && !this.ended) {
      const patch = msg.room;
      this.room = {
        ...this.room,
        track_id: patch.track_id ?? this.room.track_id,
        track_title: patch.track_title ?? this.room.track_title,
        track_artist: patch.track_artist ?? this.room.track_artist,
        artwork_url: patch.artwork_url !== undefined ? patch.artwork_url : this.room.artwork_url,
        duration_sec: patch.duration_sec ?? this.room.duration_sec,
        position_sec: patch.position_sec ?? this.room.position_sec,
        is_playing: patch.is_playing ?? this.room.is_playing,
        updated_epoch_ms: Date.now(),
      };
      await this.ctx.storage.put("room", this.room);
      this.broadcast(
        {
          type: "event",
          event: msg.event || "state",
          room: this.room,
        },
        ws
      );
    }
  }

  async webSocketClose(ws: WebSocket, code: number, reason: string) {
    try {
      ws.close(code, reason);
    } catch {}
  }
}

export default {
  async fetch(request: Request, env: Env): Promise<Response> {
    if (request.method === "OPTIONS") {
      return new Response(null, { status: 204, headers: CORS_HEADERS });
    }
    const url = new URL(request.url);
    const parts = url.pathname.split("/").filter(Boolean);

    if (url.pathname === "/health" || parts.length === 0) {
      return jsonResponse({ ok: true, service: "uphold-listen" });
    }

    if (parts[0] === "rooms" && parts.length === 1 && request.method === "POST") {
      let body: Partial<ListenRoomState> = {};
      try {
        body = (await request.json()) as Partial<ListenRoomState>;
      } catch {}
      const code = normalizeCode(body.code || "") || generateCode();
      const id = env.ROOMS.idFromName(code);
      const stub = env.ROOMS.get(id);
      return stub.fetch(
        new Request(`https://do.internal/create`, {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ ...body, code }),
        })
      );
    }

    if (parts[0] === "rooms" && parts.length >= 2) {
      const code = normalizeCode(parts[1]);
      if (!code) {
        return jsonResponse({ error: "Invalid room code" }, 400);
      }
      const id = env.ROOMS.idFromName(code);
      const stub = env.ROOMS.get(id);

      if (parts.length === 2 && request.method === "GET") {
        return stub.fetch(new Request(`https://do.internal/state`, { method: "GET" }));
      }
      if (parts.length === 2 && request.method === "DELETE") {
        return stub.fetch(new Request(`https://do.internal/end`, { method: "DELETE" }));
      }
      if (parts.length === 3 && parts[2] === "event" && request.method === "POST") {
        return stub.fetch(
          new Request(`https://do.internal/event`, {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: await request.text(),
          })
        );
      }
      if (parts.length === 3 && parts[2] === "ws") {
        return stub.fetch(request);
      }
    }

    return jsonResponse({ error: "Not found" }, 404);
  },
};
