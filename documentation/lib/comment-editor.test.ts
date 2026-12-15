// Responsibility: Verifies serialized editor saves, generated-ID reuse, and queued deletion.

import assert from "node:assert/strict";
import { test } from "node:test";
import { createCommentWriter, type CommentEditorDraft } from "./comment-editor";
import type { DocComment } from "./comment-store";

const draft: CommentEditorDraft = {
  page: "/docs/editor-check",
  title: "Editor check",
  body: "first",
  type: "issue",
  anchor: { quote: "selection", prefix: "", suffix: "", locator: "" },
  clientKey: "client-key",
  isNew: true,
};

function saved(id: string, value: Record<string, unknown>): DocComment {
  return {
    ...value,
    id,
    schemaVersion: 4,
    createdAt: 10,
    updatedAt: 11,
  } as DocComment;
}

test("serializes concurrent autosave and close without duplicating inserts", async () => {
  const inputs: Array<Record<string, unknown>> = [];
  let releaseFirst!: (comment: DocComment) => void;
  const save = ((input: Record<string, unknown>) => {
    inputs.push(input);
    if (inputs.length === 1) return new Promise<DocComment>((resolve) => {
      releaseFirst = resolve;
    });
    return Promise.resolve(saved("generated-id", input));
  }) as Parameters<typeof createCommentWriter>[0];
  const writer = createCommentWriter(save);

  const autosave = writer.save(draft);
  const closeSave = writer.save({ ...draft, body: "latest" });
  await Promise.resolve();
  assert.equal(inputs.length, 1);
  releaseFirst(saved("generated-id", inputs[0]));
  await Promise.all([autosave, closeSave]);

  assert.equal(inputs.length, 2);
  assert.equal(inputs[0].id, undefined);
  assert.equal(inputs[1].id, "generated-id");
  assert.equal(inputs[1].body, "latest");
});

test("waits for pending save before deleting the generated record", async () => {
  let releaseSave!: (comment: DocComment) => void;
  const removed: string[] = [];
  const save = (() => new Promise<DocComment>((resolve) => {
    releaseSave = resolve;
  })) as Parameters<typeof createCommentWriter>[0];
  const writer = createCommentWriter(save);
  const pendingSave = writer.save(draft);
  const pendingRemove = writer.remove(draft, async (id) => {
    removed.push(id);
  });

  await Promise.resolve();
  assert.deepEqual(removed, []);
  releaseSave(saved("generated-id", {}));
  await Promise.all([pendingSave, pendingRemove]);
  assert.deepEqual(removed, ["generated-id"]);
});

test("a failed queued write does not prevent a later retry", async () => {
  let attempt = 0;
  const save = ((input: Record<string, unknown>) => {
    attempt += 1;
    if (attempt === 1) return Promise.reject(new Error("temporary failure"));
    return Promise.resolve(saved("retry-id", input));
  }) as Parameters<typeof createCommentWriter>[0];
  const writer = createCommentWriter(save);

  await assert.rejects(writer.save(draft), /temporary failure/);
  const retried = await writer.save(draft);
  assert.equal(retried.id, "retry-id");
  assert.equal(attempt, 2);
});
