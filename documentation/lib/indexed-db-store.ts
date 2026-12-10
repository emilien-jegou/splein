// Responsibility: Provides schema-derived IndexedDB stores and a shared validated database handle.

import { Effect, Schema } from "effect";
import { requestResult, runTransaction } from "./indexed-db-transaction";

const DATABASE_NAME = "riode-doc-comments";
const DATABASE_VERSION = 3;
const RECORDS = "records";
const METADATA = "metadata";
const EnvelopeSchema = Schema.Struct({
  key: Schema.String,
  store: Schema.String,
  value: Schema.Unknown,
});
const MetadataSchema = Schema.Struct({
  key: Schema.String,
  version: Schema.Int,
});

const databaseState = Symbol("databaseState");
const storeState = Symbol("storeState");
type StoreModel = Schema.ConstraintDecoder<unknown> & { readonly identifier: string };
type ModelValue<Model extends StoreModel> = Schema.Schema.Type<Model>;
type ModelVersion<Model extends StoreModel> =
  ModelValue<Model> extends { readonly schemaVersion: infer Version extends number } ? Version : number;
type GeneratedOptions = { readonly createdAt?: boolean; readonly updatedAt?: boolean };
type GeneratedFields<Model, Options> =
  ("schemaVersion" extends keyof Model ? "schemaVersion" : never)
  | (Options extends { readonly createdAt: true } ? "createdAt" extends keyof Model ? "createdAt" : never : never)
  | (Options extends { readonly updatedAt: true } ? "updatedAt" extends keyof Model ? "updatedAt" : never : never);
type StoreInput<Model, Options> =
  Omit<Model, GeneratedFields<Model, Options> | Extract<"id", keyof Model>>
  & Partial<Pick<Model, Extract<"id", keyof Model>>>;
type Migration = (record: unknown) => unknown;

export type ReadyDatabase = {
  readonly [databaseState]: "ready";
  close(): void;
};

type DatabaseHandle = ReadyDatabase & {
  readonly [databaseState]: "ready";
  readonly raw: IDBDatabase;
};

export type ReadyStore<Model extends StoreModel, Options extends GeneratedOptions> = {
  readonly [storeState]: "ready";
  readonly schemaVersion: ModelVersion<Model>;
  list(): Promise<ModelValue<Model>[]>;
  save(value: StoreInput<ModelValue<Model>, Options>): Promise<ModelValue<Model>>;
  remove(id: string): Promise<void>;
};

export function createDb(): Promise<ReadyDatabase> {
  return Effect.runPromise(Effect.tryPromise(() => new Promise<ReadyDatabase>((resolve, reject) => {
    const request = indexedDB.open(DATABASE_NAME, DATABASE_VERSION);
    let blocked = false;
    request.onupgradeneeded = (event) => migrateDatabase(request, (event as IDBVersionChangeEvent).oldVersion);
    request.onsuccess = () => {
      const database = request.result;
      if (blocked) {
        database.close();
        return;
      }
      let isClosed = false;
      const close = () => {
        if (isClosed) return;
        isClosed = true;
        database.close();
      };
      database.onversionchange = close;
      resolve({ [databaseState]: "ready", raw: database, close } as DatabaseHandle);
    };
    request.onerror = () => reject(request.error);
    request.onblocked = () => {
      blocked = true;
      reject(new Error("Opening the local comment database is blocked by another tab."));
    };
  })));
}

function migrateDatabase(request: IDBOpenDBRequest, previousVersion: number) {
  const database = request.result;
  const transaction = request.transaction;
  if (!transaction) return;
  if (!database.objectStoreNames.contains(RECORDS)) {
    database.createObjectStore(RECORDS, { keyPath: "key" });
  }
  if (!database.objectStoreNames.contains(METADATA)) {
    database.createObjectStore(METADATA, { keyPath: "key" });
  }
  if (previousVersion >= 1 && database.objectStoreNames.contains("comments")) {
    const legacy = transaction.objectStore("comments");
    const records = transaction.objectStore(RECORDS);
    const metadata = transaction.objectStore(METADATA);
    const cursor = legacy.openCursor();
    cursor.onsuccess = () => {
      const current = cursor.result;
      if (!current) return;
      const value = current.value as { id?: string } | null;
      const id = typeof value?.id === "string" ? value.id : String(current.primaryKey);
      records.put({
        key: `riode/documentation/DocComment:${id}`,
        store: "riode/documentation/DocComment",
        value: current.value,
      });
      current.continue();
    };
    metadata.put({ key: "riode/documentation/DocComment", version: 1 });
  }
}

export function defineStore<
  Model extends StoreModel,
  Options extends GeneratedOptions & { readonly version: ModelVersion<Model> },
>(
  model: Model,
  options: Options & { readonly migrations?: Readonly<Record<number, Migration>> },
) {
  return {
    async load(database: ReadyDatabase): Promise<ReadyStore<Model, Options>> {
      const raw = (database as DatabaseHandle).raw;
      await validateStore(raw, model, options);
      return makeReadyStore(raw, model, options);
    },
  };
}
function validateStore<Model extends StoreModel>(
  database: IDBDatabase,
  model: Model,
  options: { version: ModelVersion<Model>; migrations?: Readonly<Record<number, Migration>> },
): Promise<void> {
  const metadataKey = model.identifier;
  return runTransaction(database, [RECORDS, METADATA], "readwrite", (stores, tx) =>
    new Promise<void>((resolve, reject) => {
      const records = stores[RECORDS];
      const metadata = stores[METADATA];
      const rowsRequest = records.getAll();
      const versionRequest = metadata.get(metadataKey);
      const finishValidation = () => {
        if (rowsRequest.readyState !== "done" || versionRequest.readyState !== "done") return;
        try {
          const rows = (rowsRequest.result as unknown[])
            .map((value) => Schema.decodeUnknownSync(EnvelopeSchema)(value))
            .filter((row) => row.store === model.identifier);
          const storedVersion = versionRequest.result === undefined
            ? rows.length === 0 ? options.version : -1
            : Schema.decodeUnknownSync(MetadataSchema)(versionRequest.result).version;
          if (storedVersion < 0 || storedVersion > options.version) {
            throw new Error(`Unsupported schema version ${storedVersion} for ${model.identifier}.`);
          }
          const migrated = rows.map((row) => ({
            ...row,
            value: decodeVersioned(row.value, storedVersion, model, options),
          }));
          migrated.forEach((row) => records.put(row));
          metadata.put({ key: metadataKey, version: options.version });
          resolve();
        } catch (error) {
          reject(error);
          tx.abort();
        }
      };
      rowsRequest.onsuccess = finishValidation;
      versionRequest.onsuccess = finishValidation;
    }),
  );
}

function decodeVersioned<Model extends StoreModel>(
  input: unknown,
  storedVersion: number,
  model: Model,
  options: { version: ModelVersion<Model>; migrations?: Readonly<Record<number, Migration>> },
): ModelValue<Model> {
  let version = storedVersion;
  let candidate = input;
  while (version < options.version) {
    const migration = options.migrations?.[version];
    if (!migration) throw new Error(`Missing ${model.identifier} migration from version ${version}.`);
    candidate = migration(candidate);
    version += 1;
  }
  return Schema.decodeUnknownSync(model)(candidate) as ModelValue<Model>;
}

function makeReadyStore<
  Model extends StoreModel,
  Options extends GeneratedOptions & { readonly version: ModelVersion<Model> },
>(
  database: IDBDatabase,
  model: Model,
  options: Options,
): ReadyStore<Model, Options> {
  return {
    [storeState]: "ready",
    schemaVersion: options.version,
    list() {
      return runTransaction(database, [RECORDS], "readonly", (stores) =>
        requestResult(stores[RECORDS].getAll()),
      ).then((rows) => (rows as Array<{ store: string; value: unknown }>)
        .filter((row) => row.store === model.identifier)
        .map((row) => Schema.decodeUnknownSync(model)(row.value) as ModelValue<Model>));
    },
    save(value) {
      const input = value as Record<string, unknown>;
      const id = typeof input.id === "string" ? input.id : crypto.randomUUID();
      const key = `${model.identifier}:${id}`;
      return runTransaction(database, [RECORDS], "readwrite", (stores) =>
        new Promise<ModelValue<Model>>((resolve, reject) => {
          const records = stores[RECORDS];
          const request = records.get(key);
          request.onsuccess = () => {
            try {
              const prior = request.result as { value?: Record<string, unknown> } | undefined;
              const now = Date.now();
              const record = {
                ...input,
                id,
                schemaVersion: options.version,
                ...(options.createdAt ? { createdAt: prior?.value?.createdAt ?? now } : {}),
                ...(options.updatedAt ? { updatedAt: now } : {}),
              };
              const validated = Schema.decodeUnknownSync(model)(record) as ModelValue<Model>;
              records.put({ key, store: model.identifier, value: validated });
              resolve(validated);
            } catch (error) {
              reject(error);
            }
          };
          request.onerror = () => reject(request.error);
        }),
      );
    },
    remove(id) {
      return runTransaction(database, [RECORDS], "readwrite", (stores) =>
        requestResult(stores[RECORDS].delete(`${model.identifier}:${id}`)),
      ).then(() => undefined);
    },
  };
}
