import { useEffect } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { DiscoveredDevice, LocalDevice } from "../../types/device";
import { useDeviceStore } from "../../stores/deviceStore";
import { listTrustedDevices } from "../../services/pairing";

const DEVICES_UPDATED_EVENT = "discovery://devices-updated";

function toLocalDevices(devices: DiscoveredDevice[]): LocalDevice[] {
  return devices.map((device) => ({
    ...device,
    trusted: false,
    status: "online",
  }));
}

export function useDiscovery() {
  const setDevices = useDeviceStore((state) => state.setDevices);
  const setTrustedDeviceIds = useDeviceStore(
    (state) => state.setTrustedDeviceIds,
  );

  useEffect(() => {
    let disposed = false;
    let receivedUpdate = false;
    let unlisten: (() => void) | undefined;

    void listen<DiscoveredDevice[]>(DEVICES_UPDATED_EVENT, ({ payload }) => {
      receivedUpdate = true;
      setDevices(toLocalDevices(payload));
    })
      .then((stopListening) => {
        if (disposed) {
          stopListening();
          return;
        }

        unlisten = stopListening;
        return Promise.all([
          invoke<DiscoveredDevice[]>("get_discovered_devices"),
          listTrustedDevices(),
        ]).then(([devices, trustedDevices]) => {
          if (disposed) {
            return;
          }
          setTrustedDeviceIds(trustedDevices.map((device) => device.deviceId));
          if (!receivedUpdate) {
            setDevices(toLocalDevices(devices));
          }
        });
      })
      .catch((error: unknown) => {
        console.error("Failed to initialize device discovery", error);
      });

    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [setDevices, setTrustedDeviceIds]);
}
