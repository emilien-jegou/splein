// Responsibility: Verifies comment store persistence, generated fields, and legacy migration.

import assert from "node:assert/strict";
import { beforeEach, test } from "node:test";
import { indexedDB } from "fake-indexeddb";
import { DocStore } from "./comment-store";
import { createDb } from "./indexed-db-store";

Object.assign(globalThis, { indexedDB });

const DATABASE = "riode-doc-comments";
const PAGE = "/docs/persistence-check";
const ANCHOR = { quote: "selected phrase", prefix: "before ", suffix: " after", locator: "" };

function openLegacyDatabase(): Promise<void> {
  return new Promise((resolve, reject) => {
    const request = indexedDB.open(DATABASE, 1);
    request.onupgradeneeded = () => {
      request.result.createObjectStore("comments", { keyPath: "id" });
    };
    request.onsuccess = () => {
      const database = request.result;
      const transaction = database.transaction("comments", "readwrite");
      transaction.objectStore("comments").put({
        id: "legacy-id",
        page: PAGE,
        title: "Persistence check",
        body: "Migrated",
        anchor: ANCHOR,
        createdAt: 100,
        updatedAt: 200,
      });
      transaction.oncomplete = () => {
        database.close();
        resolve();
      };
      transaction.onerror = () => reject(transaction.error);
    };
    request.onerror = () => reject(request.error);
  });
}

function deleteDatabase(): Promise<void> {
  return new Promise((resolve, reject) => {
    const request = indexedDB.deleteDatabase(DATABASE);
    request.onsuccess = () => resolve();
    request.onerror = () => reject(request.error);
  });
}

function seedCurrentDatabase(version: number, value: unknown): Promise<void> {
  return new Promise((resolve, reject) => {
    const request = indexedDB.open(DATABASE, 3);
    request.onupgradeneeded = () => {
      request.result.createObjectStore("records", { keyPath: "key" });
      request.result.createObjectStore("metadata", { keyPath: "key" });
    };
    request.onsuccess = () => {
      const database = request.result;
      const transaction = database.transaction(["records", "metadata"], "readwrite");
      transaction.objectStore("records").put({
        key: "riode/documentation/DocComment:invalid",
        store: "riode/documentation/DocComment",
        value,
      });
      transaction.objectStore("metadata").put({
        key: "riode/documentation/DocComment",
        version,
      });
      transaction.oncomplete = () => {
        database.close();
        resolve();
      };
      transaction.onerror = () => reject(transaction.error);
    };
    request.onerror = () => reject(request.error);
  });
}

function readMetadataVersion(): Promise<number> {
  return new Promise((resolve, reject) => {
    const request = indexedDB.open(DATABASE, 3);
    request.onsuccess = () => {
      const database = request.result;
      const transaction = database.transaction("metadata", "readonly");
      const get = transaction.objectStore("metadata").get("riode/documentation/DocComment");
      get.onsuccess = () => {
        resolve(get.result.version);
        database.close();
      };
      get.onerror = () => reject(get.error);
    };
    request.onerror = () => reject(request.error);
  });
}

beforeEach(async () => {
  await deleteDatabase();
});

test("migrates legacy comments and manages generated fields across writes", async () => {
  await openLegacyDatabase();
  const database = await createDb();
  const store = await DocStore.load(database);

  const migrated = await store.list();
  assert.equal(migrated.length, 1);
  assert.equal(migrated[0].id, "legacy-id");
  assert.equal(migrated[0].schemaVersion, 4);
  assert.equal(migrated[0].type, "issue");

  const created = await store.save({
    page: PAGE,
    title: "Persistence check",
    body: "First version",
    type: "none",
    anchor: ANCHOR,
  });
  assert.ok(created.id);
  assert.equal(created.schemaVersion, 4);
  assert.ok(created.createdAt > 0);
  assert.ok(created.updatedAt > 0);

  const updated = await store.save({
    id: created.id,
    page: PAGE,
    title: "Persistence check",
    body: "Updated",
    type: "none",
    anchor: ANCHOR,
  });
  assert.equal(updated.id, created.id);
  assert.equal(updated.createdAt, created.createdAt);
  assert.ok(updated.updatedAt >= created.updatedAt);
  assert.equal(updated.body, "Updated");

  await store.remove(created.id);
  const remaining = await store.list();
  assert.deepEqual(remaining.map(({ id }) => id), ["legacy-id"]);
  database.close();
});

test("rejects malformed rows without advancing schema metadata", async () => {
  await seedCurrentDatabase(1, { id: "invalid", schemaVersion: 1 });
  const database = await createDb();
  await assert.rejects(DocStore.load(database));
  assert.equal(await readMetadataVersion(), 1);
  database.close();
});

test("rejects a database schema version newer than the model", async () => {
  await seedCurrentDatabase(99, {
    id: "future",
    schemaVersion: 4,
    type: "issue",
    page: PAGE,
    title: "Future",
    body: "Future schema",
    anchor: ANCHOR,
    createdAt: 1,
    updatedAt: 1,
  });
  const database = await createDb();
  await assert.rejects(DocStore.load(database), (error: unknown) =>
    error instanceof Error
    && error.cause instanceof Error
    && error.cause.message.includes("Unsupported schema version 99"),
  );
  assert.equal(await readMetadataVersion(), 99);
  database.close();
});
