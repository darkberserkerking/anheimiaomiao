export interface AppMetadata {
  name: string;
  version: string;
  mode: string;
}

export type EventPayload = Record<string, unknown> | null;
