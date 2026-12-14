export type DeviceOS = "windows" | "macos" | "linux" | "unknown";

export type DeviceStatus = "online" | "offline";

export interface LocalDevice {
  id: string;
  displayName: string;
  os: DeviceOS;
  ip: string;
  port: number;
  trusted: boolean;
  status: DeviceStatus;
}

export type DiscoveredDevice = Pick<
  LocalDevice,
  "id" | "displayName" | "os" | "ip" | "port"
>;

export interface TrustedDevice {
  deviceId: string;
  deviceName: string;
  publicKey: string;
  trustedAt: string;
  lastSeenAt: string | null;
}

export interface PairingSession {
  deviceId: string;
  deviceName: string;
  fingerprint: string;
  verificationCode: string;
  expiresAt: number;
}
