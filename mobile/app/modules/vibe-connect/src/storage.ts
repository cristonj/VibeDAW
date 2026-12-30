import type { Device, Store } from "./remote";

export function browserStorage(): Store {
  let database: Promise<IDBDatabase> | undefined;
  function open() {
    return (database ??= new Promise<IDBDatabase>((resolve, reject) => {
      const request = indexedDB.open("vibe-remote", 1);
      request.onupgradeneeded = () => request.result.createObjectStore("library");
      request.onsuccess = () => resolve(request.result);
      request.onerror = () => reject(request.error);
    }));
  }
  // Check the identity and mutate in one transaction. A late preview or
  // download from another tab must never repopulate an unlinked library.
  async function run<T>(
    mode: IDBTransactionMode,
    owner: string | null | undefined,
    action: (store: IDBObjectStore) => IDBRequest,
  ): Promise<T> {
    const db = await open();
    return new Promise((resolve, reject) => {
      const tx = db.transaction("library", mode);
      const store = tx.objectStore("library");
      const device = store.get("device");
      let result: IDBRequest;
      tx.oncomplete = () => resolve(result.result);
      tx.onabort = () => reject(tx.error ?? new Error("Pairing changed. Reopen Vibe."));
      device.onsuccess = () => {
        if (owner !== undefined && (device.result?.session ?? null) !== owner) {
          tx.abort();
          return;
        }
        try { result = action(store); }
        catch (e) { tx.abort(); reject(e); }
      };
    });
  }
  return {
    device: () => run<Device | undefined>("readonly", undefined, (s) => s.get("device")),
    replace: (owner, device) => run("readwrite", owner, (s) => {
      const clear = s.clear();
      return device ? s.put(device, "device") : clear;
    }),
    get: (owner, key) => run("readonly", owner, (s) => s.get(key)),
    put: (owner, key, value) => run("readwrite", owner, (s) => s.put(value, key)),
    remove: (owner, key) => run("readwrite", owner, (s) => s.delete(key)),
    list: (owner) => run("readonly", owner, (s) =>
      s.getAll(IDBKeyRange.bound("mix/", "mix/\uffff"))),
  };
}
