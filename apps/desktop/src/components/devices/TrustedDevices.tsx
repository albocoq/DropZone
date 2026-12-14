import { useEffect, useState } from "react";
import { Plus, ShieldCheck, ShieldOff } from "lucide-react";
import { listTrustedDevices, revokeTrustedDevice } from "../../services/pairing";
import { useDeviceStore } from "../../stores/deviceStore";
import { showToast } from "../../stores/toastStore";
import type { TrustedDevice } from "../../types/device";

function TrustedDevices() {
  const [devices, setDevices] = useState<TrustedDevice[]>([]);
  const [loading, setLoading] = useState(true);
  const [revokingDeviceId, setRevokingDeviceId] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const selectedDeviceId = useDeviceStore((state) => state.selectedDeviceId);
  const selectDevice = useDeviceStore((state) => state.selectDevice);
  const setDeviceTrusted = useDeviceStore((state) => state.setDeviceTrusted);

  useEffect(() => {
    let disposed = false;
    void listTrustedDevices()
      .then((trustedDevices) => {
        if (!disposed) {
          setDevices(trustedDevices);
          setLoading(false);
        }
      })
      .catch((loadError: unknown) => {
        if (!disposed) {
          setError(loadError instanceof Error ? loadError.message : String(loadError));
          setLoading(false);
        }
      });

    return () => {
      disposed = true;
    };
  }, []);

  async function revoke(device: TrustedDevice) {
    setRevokingDeviceId(device.deviceId);
    setError(null);
    try {
      await revokeTrustedDevice(device.deviceId);
      setDevices((current) =>
        current.filter((trustedDevice) => trustedDevice.deviceId !== device.deviceId),
      );
      setDeviceTrusted(device.deviceId, false);
      if (selectedDeviceId === device.deviceId) {
        selectDevice(null);
      }
      showToast({
        kind: "success",
        title: "Appareil révoqué",
        description: device.deviceName,
      });
    } catch (revokeError: unknown) {
      setError(
        revokeError instanceof Error ? revokeError.message : String(revokeError),
      );
    } finally {
      setRevokingDeviceId(null);
    }
  }

  return (
    <section
      className="settings-card glass-panel trusted-devices-card"
      aria-labelledby="trusted-devices-title"
    >
      <div className="settings-card-heading">
        <div className="settings-icon">
          <ShieldCheck aria-hidden="true" size={18} />
        </div>
        <div>
          <h2 id="trusted-devices-title">Appareils approuvés</h2>
          <p>Gère les appareils associés et leurs autorisations.</p>
        </div>
        <a className="settings-action trusted-add-device" href="#nearby-devices">
          <Plus aria-hidden="true" size={14} />
          Associer un appareil
        </a>
      </div>

      {loading ? (
        <p className="settings-message">Chargement des appareils…</p>
      ) : devices.length === 0 ? (
        <p className="settings-message">Aucun appareil n’est encore approuvé.</p>
      ) : (
        <ul className="trusted-device-list">
          {devices.map((device) => (
            <li className="trusted-device-row" key={device.deviceId}>
              <span className="trusted-device-mark" aria-hidden="true">
                <ShieldCheck size={16} />
              </span>
              <span className="trusted-device-details">
                <strong>{device.deviceName}</strong>
                <span>
                  {device.lastSeenAt
                    ? `Vu le ${new Date(device.lastSeenAt).toLocaleDateString()}`
                    : `Approuvé le ${new Date(device.trustedAt).toLocaleDateString()}`}
                </span>
              </span>
              <button
                className="settings-action settings-action-danger"
                type="button"
                disabled={revokingDeviceId !== null}
                onClick={() => void revoke(device)}
              >
                <ShieldOff aria-hidden="true" size={14} />
                {revokingDeviceId === device.deviceId ? "Révocation…" : "Révoquer"}
              </button>
            </li>
          ))}
        </ul>
      )}
      {error && (
        <p className="settings-error" role="alert">
          {error}
        </p>
      )}
    </section>
  );
}

export default TrustedDevices;
