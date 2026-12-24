import type { RoomView, ServerMsg } from "./types";

export type Send = (msg: Record<string, unknown>) => void;

export interface Connection {
  send: Send;
  close: () => void;
}

/** Connect to a room's WebSocket. `onSnapshot` gets every authoritative view. */
export function connect(
  id: string,
  name: string | null,
  onSnapshot: (room: RoomView, you: string) => void,
  onError: (message: string) => void,
  onStatus: (connected: boolean) => void,
): Connection {
  const proto = location.protocol === "https:" ? "wss:" : "ws:";
  const qs =
    "?" +
    new URLSearchParams({
      name: name ?? "",
      token: localStorage.getItem("seat-" + id) ?? "",
    });
  const ws = new WebSocket(
    `${proto}//${location.host}/api/rooms/${encodeURIComponent(id)}/ws${qs}`,
  );

  ws.onopen = () => onStatus(true);
  ws.onclose = () => onStatus(false);
  ws.onerror = () => onStatus(false);
  ws.onmessage = (event) => {
    let msg: ServerMsg;
    try {
      msg = JSON.parse(event.data as string) as ServerMsg;
    } catch {
      return;
    }
    if (msg.t === "snapshot") onSnapshot(msg.room, msg.you);
    else if (msg.t === "error") onError(msg.message);
  };

  const ping = window.setInterval(() => {
    if (ws.readyState === WebSocket.OPEN)
      ws.send(JSON.stringify({ t: "ping" }));
  }, 30_000);

  return {
    send: (m) => {
      if (ws.readyState === WebSocket.OPEN) ws.send(JSON.stringify(m));
    },
    close: () => {
      window.clearInterval(ping);
      ws.close();
    },
  };
}

export async function createRoom(
  name: string,
  live_scores: boolean,
): Promise<{ id: string; token: string }> {
  const res = await fetch("/api/rooms", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ name, live_scores }),
  });
  if (!res.ok) throw new Error(`Could not create room: ${res.status}`);
  return res.json() as Promise<{ id: string; token: string }>;
}

export async function leaderboard(): Promise<
  { name: string; score: number }[]
> {
  const res = await fetch("/api/leaderboard");
  if (!res.ok) return [];
  return res.json() as Promise<{ name: string; score: number }[]>;
}
