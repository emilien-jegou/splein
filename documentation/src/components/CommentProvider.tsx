"use client";

// Responsibility: Provides the comment repository operations over the shared database.

import {
  useRef,
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useState,
  type ReactNode,
} from "react";
import { DocStore, type DocComment } from "@/lib/comment-store";
import { useDatabase } from "./DatabaseProvider";

type CommentContextValue = {
  comments: DocComment[];
  status: "loading" | "ready" | "error";
  error: Error | null;
  save(input: Parameters<Awaited<ReturnType<typeof DocStore.load>>["save"]>[0]): Promise<DocComment>;
  remove(id: string): Promise<void>;
};

const CommentContext = createContext<CommentContextValue | null>(null);

export default function CommentProvider({ children }: { children: ReactNode }) {
  const databaseState = useDatabase();
  const [store, setStore] = useState<Awaited<ReturnType<typeof DocStore.load>> | null>(null);
  const [comments, setComments] = useState<DocComment[]>([]);
  const [status, setStatus] = useState<CommentContextValue["status"]>("loading");
  const [error, setError] = useState<Error | null>(null);
  const channel = useRef<BroadcastChannel | null>(null);

  useEffect(() => {
    if (databaseState.status === "loading") return;
    if (databaseState.status === "error") {
      setError(databaseState.error);
      setStatus("error");
      return;
    }

    let active = true;
    setStatus("loading");
    void DocStore.load(databaseState.database).then((ready) => {
      if (!active) return;
      setStore(ready);
      setStatus("ready");
      setError(null);
      if (typeof BroadcastChannel !== "undefined") {
        channel.current?.close();
        channel.current = new BroadcastChannel("riode-doc-comments");
        channel.current.onmessage = () => void refreshRef.current?.();
      }
    }).catch((cause: unknown) => {
      if (!active) return;
      setError(cause instanceof Error ? cause : new Error("Could not load comments."));
      setStatus("error");
    });
    return () => {
      active = false;
      channel.current?.close();
      channel.current = null;
    };
  }, [databaseState]);

  const refresh = useCallback(async () => {
    if (!store) return;
    try {
      setComments(await store.list());
      setError(null);
    } catch (cause) {
      setError(cause instanceof Error ? cause : new Error("Could not load comments."));
      throw cause;
    }
  }, [store]);
  const refreshRef = useRef(refresh);
  refreshRef.current = refresh;

  useEffect(() => {
    if (status === "ready") void refresh().catch(() => undefined);
  }, [refresh, status]);

  const save = useCallback(async (
    input: Parameters<NonNullable<typeof store>["save"]>[0],
  ) => {
    if (!store) throw new Error("The comment store is not ready.");
    try {
      const saved = await store.save(input);
      await refresh().catch(() => undefined);
      channel.current?.postMessage("changed");
      return saved;
    } catch (cause) {
      setError(cause instanceof Error ? cause : new Error("Could not save comment."));
      setStatus("error");
      throw cause;
    }
  }, [refresh, store]);

  const remove = useCallback(async (id: string) => {
    if (!store) throw new Error("The comment store is not ready.");
    try {
      await store.remove(id);
      await refresh().catch(() => undefined);
      channel.current?.postMessage("changed");
    } catch (cause) {
      setError(cause instanceof Error ? cause : new Error("Could not remove comment."));
      setStatus("error");
      throw cause;
    }
  }, [refresh, store]);

  const value = useMemo<CommentContextValue>(() => ({
    comments,
    status,
    error,
    save,
    remove,
  }), [comments, error, remove, save, status]);

  return <CommentContext.Provider value={value}>{children}</CommentContext.Provider>;
}

export function useComments(): CommentContextValue {
  const value = useContext(CommentContext);
  if (!value) throw new Error("useComments must be used under CommentProvider.");
  return value;
}
