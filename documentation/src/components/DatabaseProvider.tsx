"use client";

// Responsibility: Owns the shared IndexedDB connection for the documentation application.

import { createContext, useContext, useEffect, useState, type ReactNode } from "react";
import { createDb, type ReadyDatabase } from "@/lib/indexed-db-store";

type DatabaseState =
  | { status: "loading"; database: null; error: null }
  | { status: "ready"; database: ReadyDatabase; error: null }
  | { status: "error"; database: null; error: Error };

const DatabaseContext = createContext<DatabaseState | null>(null);

export default function DatabaseProvider({ children }: { children: ReactNode }) {
  const [state, setState] = useState<DatabaseState>({
    status: "loading",
    database: null,
    error: null,
  });

  useEffect(() => {
    let active = true;
    let database: ReadyDatabase | null = null;
    void createDb().then((opened) => {
      database = opened;
      if (active) {
        setState({ status: "ready", database: opened, error: null });
      } else {
        opened.close();
      }
    }).catch((cause: unknown) => {
      if (active) {
        setState({
          status: "error",
          database: null,
          error: cause instanceof Error ? cause : new Error("Could not open the local database."),
        });
      }
    });
    return () => {
      active = false;
      database?.close();
    };
  }, []);

  return <DatabaseContext.Provider value={state}>{children}</DatabaseContext.Provider>;
}

export function useDatabase(): DatabaseState {
  const state = useContext(DatabaseContext);
  if (!state) throw new Error("useDatabase must be used under DatabaseProvider.");
  return state;
}
