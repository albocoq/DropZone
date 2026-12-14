import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import AppHeader, { type AppView } from "./components/layout/AppHeader";
import NearbyDevices from "./components/devices/NearbyDevices";
import PairingModal from "./components/devices/PairingModal";
import TrustedDevices from "./components/devices/TrustedDevices";
import ReceiveSettingsPanel from "./components/settings/ReceiveSettingsPanel";
import RecentTransfers from "./components/transfers/RecentTransfers";
import TransferDropzone from "./components/transfers/TransferDropzone";
import { useDiscovery } from "./features/discovery/useDiscovery";
import { useTransferEvents } from "./features/transfers/useTransferEvents";
import { confirmPairing, startPairing } from "./services/pairing";
import { startFileTransfers } from "./services/transfers";
import { useDeviceStore } from "./stores/deviceStore";
import type { LocalDevice, PairingSession } from "./types/device";
import "./App.css";

const PAIRING_REQUEST_EVENT = "security://pairing-request";

interface PairingDialogState {
  device: LocalDevice | null;
  session: PairingSession | null;
  isConnecting: boolean;
  isConfirming: boolean;
  error: string | null;
}

function App() {
  useDiscovery();
  const transferEvents = useTransferEvents();

  const devices = useDeviceStore((state) => state.devices);
  const selectedDeviceId = useDeviceStore((state) => state.selectedDeviceId);
  const trustedDevicesLoaded = useDeviceStore(
    (state) => state.trustedDevicesLoaded,
  );
  const selectDevice = useDeviceStore((state) => state.selectDevice);
  const setDeviceTrusted = useDeviceStore((state) => state.setDeviceTrusted);
  const pairingAttempt = useRef(0);
  const [activeView, setActiveView] = useState<AppView>("transfers");
  const [pairingDialog, setPairingDialog] =
    useState<PairingDialogState | null>(null);

  useEffect(() => {
    if (trustedDevicesLoaded && selectedDeviceId === null) {
      const firstTrustedDevice = devices.find((device) => device.trusted);
      if (firstTrustedDevice) {
        selectDevice(firstTrustedDevice.id);
      }
    }
  }, [devices, selectedDeviceId, selectDevice, trustedDevicesLoaded]);

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;

    void listen<PairingSession>(PAIRING_REQUEST_EVENT, ({ payload }) => {
      const device =
        useDeviceStore
          .getState()
          .devices.find((candidate) => candidate.id === payload.deviceId) ??
        null;

      setPairingDialog((current) =>
        current ??
        {
          device,
          session: payload,
          isConnecting: false,
          isConfirming: false,
          error: null,
        },
      );
    })
      .then((stopListening) => {
        if (disposed) {
          stopListening();
          return;
        }
        unlisten = stopListening;
      })
      .catch((error: unknown) => {
        console.error("Failed to listen for incoming pairing requests", error);
      });

    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  const handleSelectDevice = useCallback(
    (deviceId: string | null) => {
      if (deviceId === null) {
        selectDevice(null);
        return;
      }

      const device = devices.find((candidate) => candidate.id === deviceId);
      if (!device) {
        return;
      }

      if (device.trusted) {
        selectDevice(device.id);
        return;
      }

      const attempt = ++pairingAttempt.current;
      setPairingDialog({
        device,
        session: null,
        isConnecting: true,
        isConfirming: false,
        error: null,
      });
      void startPairing(device.ip, device.port)
        .then((session) => {
          if (pairingAttempt.current === attempt) {
            setPairingDialog({
              device,
              session,
              isConnecting: false,
              isConfirming: false,
              error: null,
            });
          }
        })
        .catch((error: unknown) => {
          if (pairingAttempt.current === attempt) {
            setPairingDialog((current) =>
              current
                ? {
                    ...current,
                    isConnecting: false,
                    error:
                      error instanceof Error ? error.message : String(error),
                  }
                : null,
            );
          }
        });
    },
    [devices, selectDevice],
  );

  const handleCancelPairing = useCallback(() => {
    pairingAttempt.current += 1;
    setPairingDialog(null);
  }, []);

  const handleConfirmPairing = useCallback(async () => {
    if (!pairingDialog?.session) {
      return;
    }
    const { session } = pairingDialog;
    setPairingDialog((current) =>
      current ? { ...current, isConfirming: true, error: null } : null,
    );

    try {
      await confirmPairing(session.deviceId, session.verificationCode);
      setDeviceTrusted(session.deviceId, true);
      if (
        useDeviceStore
          .getState()
          .devices.some((device) => device.id === session.deviceId)
      ) {
        selectDevice(session.deviceId);
      }
      setPairingDialog(null);
    } catch (error: unknown) {
      setPairingDialog((current) =>
        current
          ? {
              ...current,
              isConfirming: false,
              error: error instanceof Error ? error.message : String(error),
            }
          : null,
      );
    }
  }, [pairingDialog, selectDevice, setDeviceTrusted]);

  const selectedDevice =
    devices.find((device) => device.id === selectedDeviceId) ?? null;

  const handleSendFiles = useCallback(
    async (paths: string[]) => {
      if (!selectedDevice) {
        throw new Error("Choisis un appareil cible avant l’envoi.");
      }
      await startFileTransfers(selectedDevice.id, paths);
    },
    [selectedDevice],
  );

  return (
    <main className="app-shell">
      <AppHeader activeView={activeView} onNavigate={setActiveView} />
      <div className="app-content">
        {activeView === "transfers" && (
          <>
            <TransferDropzone
              targetDevice={selectedDevice}
              onSendFiles={handleSendFiles}
            />
            <NearbyDevices
              devices={devices}
              selectedDeviceId={selectedDeviceId}
              onSelectDevice={handleSelectDevice}
            />
            <RecentTransfers
              transfers={transferEvents.transfers}
              incomingOffers={transferEvents.offers}
              onAccept={transferEvents.accept}
              onReject={transferEvents.reject}
            />
          </>
        )}
        {activeView === "devices" && (
          <>
            <TrustedDevices />
            <NearbyDevices
              devices={devices}
              selectedDeviceId={selectedDeviceId}
              onSelectDevice={handleSelectDevice}
            />
            <ReceiveSettingsPanel />
          </>
        )}
      </div>
      {pairingDialog && (
        <PairingModal
          device={pairingDialog.device}
          session={pairingDialog.session}
          isConnecting={pairingDialog.isConnecting}
          isConfirming={pairingDialog.isConfirming}
          error={pairingDialog.error}
          onConfirm={() => void handleConfirmPairing()}
          onCancel={handleCancelPairing}
        />
      )}
    </main>
  );
}

export default App;
