// Responsibility: Runs typed IndexedDB requests and commits their transactions safely.

import { Effect } from "effect";

export function requestResult<T>(request: IDBRequest<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
  });
}

export function runTransaction<T>(
  database: IDBDatabase,
  stores: string[],
  mode: IDBTransactionMode,
  run: (objectStores: Record<string, IDBObjectStore>, transaction: IDBTransaction) => Promise<T>,
): Promise<T> {
  return Effect.runPromise(Effect.tryPromise(() => new Promise((resolve, reject) => {
    const tx = database.transaction(stores, mode);
    const objectStores = Object.fromEntries(stores.map((name) => [name, tx.objectStore(name)]));
    let result: T;
    let hasResult = false;
    let operationError: unknown;
    void run(objectStores, tx).then((value) => {
      result = value;
      hasResult = true;
    }).catch((error: unknown) => {
      operationError = error;
      try {
        tx.abort();
      } catch {
        reject(error);
      }
    });
    tx.onerror = () => reject(tx.error);
    tx.onabort = () => reject(operationError ?? tx.error);
    tx.oncomplete = () => {
      if (hasResult) resolve(result);
      else reject(new Error("IndexedDB transaction completed before the operation finished."));
    };
  })));
}
