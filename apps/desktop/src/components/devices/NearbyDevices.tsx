import {
  Laptop,
  Monitor,
  Shield,
  ShieldCheck,
  Smartphone,
} from "lucide-react";
import type { LocalDevice } from "../../types/device";

interface NearbyDevicesProps {
  devices: LocalDevice[];
  selectedDeviceId: string | null;
  onSelectDevice: (deviceId: string | null) => void;
}

function getOperatingSystemName(os: LocalDevice["os"]) {
  switch (os) {
    case "windows":
      return "Windows";
    case "macos":
      return "macOS";
    case "linux":
      return "Linux";
    default:
      return "Système inconnu";
  }
}

function DeviceIcon({ os }: { os: LocalDevice["os"] }) {
  if (os === "windows") {
    return <Monitor aria-hidden="true" size={18} />;
  }
  if (os === "unknown") {
    return <Smartphone aria-hidden="true" size={18} />;
  }
  return <Laptop aria-hidden="true" size={18} />;
}

function NearbyDevices({
  devices,
  selectedDeviceId,
  onSelectDevice,
}: NearbyDevicesProps) {
  return (
    <section className="nearby-section" id="nearby-devices">
      <div className="section-heading">
        <h2>Appareils à proximité</h2>
        <span className="device-count">
          {devices.length} disponible{devices.length === 1 ? "" : "s"}
        </span>
      </div>

      {devices.length === 0 ? (
        <p className="empty-devices">
          Aucun appareil détecté sur le réseau local pour le moment.
        </p>
      ) : (
        <div className="device-list" role="group" aria-label="Appareils détectés">
          {devices.map((device) => {
            const isSelected = device.id === selectedDeviceId;

            return (
              <button
                className={`device-card glass-panel${isSelected ? " device-card-selected" : ""}`}
                key={device.id}
                type="button"
                aria-pressed={isSelected}
                onClick={() => onSelectDevice(device.id)}
              >
                <DeviceIcon os={device.os} />
                <span className="device-details">
                  <span className="device-name">{device.displayName}</span>
                  <span className="device-meta">
                    {getOperatingSystemName(device.os)} · {device.ip}
                  </span>
                </span>
                {device.trusted ? (
                  <span className="trust-badge">
                    <ShieldCheck
                      className="trust-icon trust-icon-verified"
                      aria-hidden="true"
                      size={15}
                    />
                    Approuvé
                  </span>
                ) : (
                  <Shield
                    className="trust-icon"
                    aria-label="Appareil non approuvé"
                    size={15}
                  />
                )}
              </button>
            );
          })}
        </div>
      )}
    </section>
  );
}

export default NearbyDevices;
