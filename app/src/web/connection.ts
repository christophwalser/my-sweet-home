// The connection of the page to one home on the server: calls and their answers, changes of
// the home, and coming back after the network or the server was away. No browser API here, so it
// can be tested.

import type { OpenedHome } from "../model";

/** Error of calls without a connection (translated by errorText). */
export const LOST = "the connection to the server is lost";

/** Pauses before the attempts to connect again, in ms; the last one repeats. */
const PAUSES = [500, 1000, 2000, 5000];
/** How long the server may take until its first message (it may have to read the home) */
const HELLO_MS = 20_000;
/** How often the connection is checked, and how long the answer may take. */
const PING_MS = 30_000;
const ANSWER_MS = 8_000;
/** A page that was busy or asleep finds the answer and the timer waiting together. */
const GRACE_MS = 1000;

/** The part of a browser's WebSocket that is used. */
export type Socket = {
  send(text: string): void;
  close(): void;
  onmessage: ((e: MessageEvent) => void) | null;
  onclose: ((e: CloseEvent) => void) | null;
};

/** "lost": was online before and tries to get back. */
export type ConnectionState = "connecting" | "online" | "lost";

/** First message of the server. */
export type Hello = {
  client: string;
  /** Another one after each start of the server */
  server: string;
  build: string;
  version: string;
  home: string;
  /** State of the home that the next changes apply to */
  id: number;
  seq: number;
  /** Number of changes of the libraries since the start of the server */
  catalog: number;
};

type Options = {
  /** Starts a connection to the home */
  open: (home: string) => Socket;
  load: (home: string) => Promise<OpenedHome>;
  /** The state of the home that the page has */
  state: () => { id: number; seq?: number } | null;
  onHello: (hello: Hello) => void;
  onState: (state: ConnectionState) => void;
  /** Events of the server; a home loaded as a whole arrives as "home-changed" too */
  onEvent: (event: string, payload: unknown) => void;
};

type Event = { event: string; payload: unknown };
type Message = { hello?: Hello } & Partial<Event> & { id?: number; ok?: unknown; error?: string };
type Waiting = { resolve: (value: unknown) => void; reject: (error: unknown) => void };
type Timer = ReturnType<typeof setTimeout>;

export class Connection {
  private socket: Socket | null = null;
  private state: ConnectionState = "connecting";
  private closed = false;
  private server: string | null = null;
  private catalog = 0;
  private attempt = 0;
  private nextId = 1;
  private readonly waiting = new Map<number, Waiting>();
  /** Events that arrive while the whole home is loaded */
  private early: Event[] | null = null;
  /** The next attempt, or the end of patience with the server */
  private timer: Timer | undefined;
  private pinging: Timer | undefined;
  private patience: Timer | undefined;

  constructor(
    private home: string,
    private readonly o: Options,
  ) {
    o.onState("connecting");
    this.connect();
  }

  /** Runs a command; rejects with the text of the error. */
  execute(command: string, params: Record<string, unknown>): Promise<unknown> {
    return this.call({ execute: { command, params } });
  }

  /** Answers a question that came as an event. */
  answer(answer: Record<string, unknown>): Promise<unknown> {
    return this.call({ answer });
  }

  /** The network is back or the page is seen again: connects or checks at once. */
  retry(): void {
    if (this.closed) return;
    if (this.state === "online") this.ping();
    else if (!this.socket) this.connect();
  }

  /** The home has another name from now on. */
  rename(home: string): void {
    this.home = home;
  }

  close(): void {
    this.closed = true;
    this.drop();
  }

  private connect(): void {
    clearTimeout(this.timer);
    const socket = this.o.open(this.home);
    this.socket = socket;
    this.timer = setTimeout(() => this.lose(socket), HELLO_MS);
    socket.onclose = () => this.lose(socket);
    socket.onmessage = (e) => {
      if (this.socket === socket) this.receive(socket, JSON.parse(String(e.data)) as Message);
    };
  }

  private receive(socket: Socket, message: Message): void {
    this.patient();
    if (message.hello) {
      void this.greet(socket, message.hello);
    } else if (message.event !== undefined) {
      const event = { event: message.event, payload: message.payload };
      if (this.early) this.early.push(event);
      else this.o.onEvent(event.event, event.payload);
    } else if (message.id !== undefined) {
      const waiting = this.waiting.get(message.id);
      this.waiting.delete(message.id);
      if (message.error !== undefined) waiting?.reject(message.error);
      else waiting?.resolve(message.ok);
    }
  }

  private async greet(socket: Socket, hello: Hello): Promise<void> {
    clearTimeout(this.timer);
    const has = this.o.state();
    const same = this.server === hello.server && has?.id === hello.id && has.seq === hello.seq;
    this.o.onHello(hello);
    // The libraries changed while this page was away
    const missed = this.server !== hello.server || this.catalog !== hello.catalog;
    if (this.server !== null && missed) this.o.onEvent("catalog-changed", null);
    if (!same) {
      this.early = [];
      let home: OpenedHome;
      try {
        home = await this.o.load(this.home);
      } catch {
        this.lose(socket);
        return;
      }
      if (this.socket !== socket) return;
      this.o.onEvent("home-changed", home);
      const early = this.early;
      this.early = null;
      for (const { event, payload } of early) this.o.onEvent(event, payload);
      // One of the events may have ended the connection
      if (this.socket !== socket) return;
    }
    this.server = hello.server;
    this.catalog = hello.catalog;
    this.attempt = 0;
    this.tell("online");
    this.pinging = setInterval(() => this.ping(), PING_MS);
  }

  private call(message: Record<string, unknown>): Promise<unknown> {
    const { socket } = this;
    if (this.state !== "online" || !socket) return Promise.reject(LOST);
    const id = this.nextId++;
    return new Promise((resolve, reject) => {
      this.waiting.set(id, { resolve, reject });
      socket.send(JSON.stringify({ id, ...message }));
    });
  }

  private ping(): void {
    const { socket } = this;
    if (!socket || this.patience !== undefined) return;
    this.call({ ping: true }).catch(() => {});
    this.patience = setTimeout(() => {
      this.patience = setTimeout(() => this.lose(socket), GRACE_MS);
    }, ANSWER_MS);
  }

  /** Any message shows that the server is there. */
  private patient(): void {
    clearTimeout(this.patience);
    this.patience = undefined;
  }

  /** Ends this connection and everything that waits for it. */
  private drop(): void {
    const { socket } = this;
    this.socket = null;
    this.early = null;
    clearTimeout(this.timer);
    clearInterval(this.pinging);
    this.patient();
    if (socket) {
      socket.onclose = null;
      socket.onmessage = null;
      socket.close();
    }
    const waiting = [...this.waiting.values()];
    this.waiting.clear();
    for (const w of waiting) w.reject(LOST);
  }

  private lose(socket: Socket): void {
    if (this.socket !== socket || this.closed) return;
    this.drop();
    this.tell("lost");
    const pause = PAUSES[Math.min(this.attempt, PAUSES.length - 1)];
    this.attempt++;
    this.timer = setTimeout(() => this.connect(), pause);
  }

  private tell(state: ConnectionState): void {
    if (this.state === state) return;
    this.state = state;
    this.o.onState(state);
  }
}
