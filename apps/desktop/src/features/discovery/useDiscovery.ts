import { useEffect } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { DiscoveredDevice, LocalDevice } from "../../types/device";
import { useDeviceStore } from "../../stores/deviceStore";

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
        return invoke<DiscoveredDevice[]>("get_discovered_devices").then(
          (devices) => {
            if (!disposed && !receivedUpdate) {
              setDevices(toLocalDevices(devices));
            }
          },
        );
      })
      .catch((error: unknown) => {
        console.error("Failed to initialize device discovery", error);
      });

    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [setDevices]);
}
