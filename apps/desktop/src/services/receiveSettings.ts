import { invoke } from "@tauri-apps/api/core";

export interface ReceiveSettings {
  destinationDir: string;
  receivingEnabled: boolean;
  autoAcceptTrusted: boolean;
}

export function getReceiveSettings() {
  return invoke<ReceiveSettings>("get_receive_settings");
}

export function setReceiveDirectory(destinationDir: string) {
  return invoke<ReceiveSettings>("set_receive_directory", { destinationDir });
}

export function setReceivingEnabled(enabled: boolean) {
  return invoke<ReceiveSettings>("set_receiving_enabled", { enabled });
}

export function setAutoAcceptTrusted(enabled: boolean) {
  return invoke<ReceiveSettings>("set_auto_accept_trusted", { enabled });
}
