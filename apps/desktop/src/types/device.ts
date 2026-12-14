export type DeviceOS = "windows" | "macos" | "linux" | "unknown";

export type DeviceStatus = "online" | "offline";

export interface LocalDevice {
  id: string;
  displayName: string;
  os: DeviceOS;
  ip: string;
  port: number;
  tlsFingerprint: string | null;
  trusted: boolean;
  status: DeviceStatus;
}

export type DiscoveredDevice = Pick<
  LocalDevice,
  "id" | "displayName" | "os" | "ip" | "port" | "tlsFingerprint"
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

export type TransferStatus =
  | "queued"
  | "connecting"
  | "preparing"
  | "waiting_for_acceptance"
  | "transferring"
  | "completed"
  | "rejected"
  | "failed";

export interface TransferProgress {
  transferId: string;
  fileName: string;
  direction: "incoming" | "outgoing";
  status: TransferStatus;
  percentage: number;
  bytesTransferred: number;
  totalBytes: number;
  bytesPerSecond: number;
}

export interface IncomingTransferOffer {
  transferId: string;
  filename: string;
  totalBytes: number;
  senderIp: string;
  senderDeviceName: string | null;
  senderTrusted: boolean;
}
