import { invoke } from "@tauri-apps/api/core";

export interface LocalIdentity {
  deviceId: string;
  deviceName: string;
  publicKey: string;
  fingerprint: string;
}

export function getLocalIdentity() {
  return invoke<LocalIdentity>("get_local_identity");
}
