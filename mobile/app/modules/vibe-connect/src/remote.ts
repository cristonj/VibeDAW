export type Device = { host: string; key: Uint8Array; session: string };
type Item = { id: string; revision: string; [field: string]: unknown };
type Mix = { item: Item; audio: Blob };
type Client = {
  host(): string;
  request(json: string, report: boolean): Promise<string>;
  received(): number;
  resume(): Promise<void>;
  close(): Promise<void>;
};
export interface Bridge {
  pair(code: string, key: Uint8Array): Promise<Client>;
  connect(host: string, key: Uint8Array): Promise<Client>;
}
export interface Store {
  device(): Promise<Device | undefined>;
  replace(owner: string | null, device?: Device): Promise<void>;
  list(owner: string): Promise<Mix[]>;
  get<T>(owner: string, key: string): Promise<T | undefined>;
  put(owner: string, key: string, data: unknown): Promise<void>;
  remove(owner: string, key: string): Promise<void>;
}

const changed = () => new Error("Pairing changed. Reopen Vibe.");
function wav(data: string) {
  const binary = atob(data);
  if (!binary.startsWith("RIFF") || binary.slice(8, 12) !== "WAVE")
    throw new Error("The computer did not send WAV audio.");
  const bytes = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i++) bytes[i] = binary.charCodeAt(i);
  return new Blob([bytes.buffer], { type: "audio/wav" });
}

/** The only durable audio is an explicit download. Editor previews, snippets
 * and listening mixes have different lengths, even at the same revision. */
export function createRemote(store: Store, load: () => Promise<Bridge>) {
  let active: { session: string; client: Promise<Client> } | undefined;
  let notify = () => {};
  const paths = new Map<string, string[]>();
  function path(channel: string, blob: Blob) {
    const urls = paths.get(channel) ?? [];
    const next = URL.createObjectURL(blob);
    urls.push(next);
    if (urls.length > 3) URL.revokeObjectURL(urls.shift()!);
    paths.set(channel, urls);
    return next;
  }
  function reset() {
    const old = active;
    active = undefined;
    void old?.client.then((client) => client.close()).catch(() => {});
    for (const urls of paths.values()) urls.forEach((url) => URL.revokeObjectURL(url));
    paths.clear();
    notify();
  }
  async function status() {
    const device = await store.device();
    return { paired: !!device, host: device?.host ?? null };
  }
  async function pair(code: string) {
    const previous = await store.device();
    const bridge = await load();
    const key = crypto.getRandomValues(new Uint8Array(32));
    const client = await bridge.pair(code.trim(), key.slice());
    const device = { host: client.host(), key, session: crypto.randomUUID() };
    try { await store.replace(previous?.session ?? null, device); }
    catch (e) { await client.close(); throw e; }
    reset();
    active = { session: device.session, client: Promise.resolve(client) };
  }
  async function unlink() {
    const previous = await store.device();
    await store.replace(previous?.session ?? null);
    reset();
  }
  async function connect(device: Device) {
    if (active?.session === device.session) return active.client;
    if (active) throw changed();
    const client = load().then((bridge) => bridge.connect(device.host, device.key.slice()));
    active = { session: device.session, client };
    try { return await client; }
    catch (e) { if (active?.client === client) active = undefined; throw e; }
  }
  async function dispatch(request: Record<string, unknown>) {
    const device = await store.device();
    if (!device) throw new Error("Pair with a computer first.");
    const { session } = device;
    const { type, id, revision, item, transfer } = request;
    if (type === "core.resume") {
      if (active) await (await active.client).resume();
      return {};
    }
    if (type === "core.progress") return { bytes: active ? (await active.client).received() : 0 };
    if (type === "core.cachedSong") return { song: await store.get(session, "song/" + id) };
    if (type === "core.downloads") return { items: (await store.list(session)).map((mix) => mix.item) };
    if (type === "core.remove") {
      await store.remove(session, "mix/" + id);
      return {};
    }
    if (type === "preview" && request.offline) {
      const mix = await store.get<Mix>(session, "mix/" + id);
      if (!mix || mix.item.revision !== revision) throw new Error("Download this song again.");
      return { path: path("listen", mix.audio), revision, format: "wav" };
    }
    const keep = type === "core.keep" ? item as Item : undefined;
    const audio = !!keep || type === "preview" || type === "snippet";
    const query = keep
      ? { type: "preview", id: keep.id, revision: keep.revision,
          listening: true, matchLoudness: !!request.matchLoudness, accept: ["wav"] }
      : audio ? { ...request, accept: ["wav"] } : request;
    const client = await connect(device);
    if (active?.session !== session) throw changed();
    const reply = JSON.parse(await client.request(JSON.stringify(query), !!transfer));
    if (active?.session !== session || (await store.device())?.session !== session) throw changed();
    if (reply.type === "error") throw new Error(reply.message);
    if (reply.song && (type === "song" || type === "song.edit") && reply.song.id === id) {
      // A full device must not turn a confirmed edit into an apparent failure.
      await store.put(session, "song/" + id, reply.song).catch(() => {});
    }
    if (!audio) return reply;
    if (!query.revision || reply.revision !== query.revision) throw new Error("The song changed.");
    const blob = wav(reply.audio);
    if (keep) {
      const saved = { ...keep, offline: true, bytes: blob.size, matchLoudness: reply.loudnessMatched === true };
      await store.put(session, "mix/" + keep.id, { item: saved, audio: blob });
      return { item: saved };
    }
    return { path: path(request.listening ? "listen" : String(type), blob), revision, format: "wav" };
  }
  async function call<T>(request: Record<string, unknown>): Promise<T> {
    try { return await dispatch(request) as T; }
    catch (reason) { throw reason instanceof Error ? reason : new Error(String(reason)); }
  }
  return { status, pair, unlink, call, onChange: (fn: () => void) => { notify = fn; } };
}
