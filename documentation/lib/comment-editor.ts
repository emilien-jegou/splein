// Responsibility: Shapes comment editor drafts and removes generated fields before persistence.

import type { DocComment, ReadyCommentStore } from "./comment-store";

export type CommentEditorDraft =
  Pick<DocComment, "page" | "title" | "body" | "anchor" | "type">
  & Partial<Pick<DocComment, "schemaVersion" | "id" | "createdAt" | "updatedAt">>
  & { clientKey: string; isNew: boolean };

export function editorDraft(comment: DocComment): CommentEditorDraft {
  return { ...comment, clientKey: comment.id, isNew: false };
}

export function saveEditorDraft(save: ReadyCommentStore["save"], draft: CommentEditorDraft) {
  const {
    clientKey: _clientKey,
    isNew: _isNew,
    schemaVersion: _version,
    createdAt: _createdAt,
    updatedAt: _updatedAt,
    ...input
  } = draft;
  return save(input);
}

export function createCommentWriter(save: ReadyCommentStore["save"]) {
  const pending = new Map<string, Promise<DocComment | null>>();

  const enqueue = (
    key: string,
    operation: (previous: DocComment | null) => Promise<DocComment | null>,
  ) => {
    const previous = pending.get(key);
    const queued = (previous ? previous.catch(() => null) : Promise.resolve(null))
      .then(operation);
    pending.set(key, queued);
    void queued.finally(() => {
      if (pending.get(key) === queued) pending.delete(key);
    }).catch(() => undefined);
    return queued;
  };

  return {
    save: async (draft: CommentEditorDraft) => {
      const saved = await enqueue(draft.clientKey, (previous) =>
        saveEditorDraft(save, previous && !draft.id ? { ...draft, id: previous.id } : draft),
      );
      if (!saved) throw new Error("Saving a comment returned no record.");
      return saved;
    },
    remove: (
      draft: CommentEditorDraft,
      removeRecord: (id: string) => Promise<void>,
    ) => enqueue(draft.clientKey, async (saved) => {
      const id = saved?.id ?? draft.id;
      if (id) await removeRecord(id);
      return null;
    }),
  };
}
