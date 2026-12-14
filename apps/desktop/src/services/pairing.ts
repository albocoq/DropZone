import { invoke } from "@tauri-apps/api/core";
import type { PairingSession, TrustedDevice } from "../types/device";

export function listTrustedDevices() {
  return invoke<TrustedDevice[]>("list_trusted_devices");
}

export function revokeTrustedDevice(deviceId: string) {
  return invoke<void>("revoke_trusted_device", { deviceId });
}

export function startPairing(host: string, port: number) {
  return invoke<PairingSession>("start_pairing", { host, port });
}

export function confirmPairing(deviceId: string, verificationCode: string) {
  return invoke<TrustedDevice>("confirm_pairing", {
    deviceId,
    verificationCode,
  });
}
