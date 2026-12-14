import { useEffect } from "react";
import AppHeader from "./components/layout/AppHeader";
import NearbyDevices from "./components/devices/NearbyDevices";
import RecentTransfers from "./components/transfers/RecentTransfers";
import TransferDropzone from "./components/transfers/TransferDropzone";
import { useDiscovery } from "./features/discovery/useDiscovery";
import { useDeviceStore } from "./stores/deviceStore";
import "./App.css";

function App() {
  useDiscovery();

  const devices = useDeviceStore((state) => state.devices);
  const selectedDeviceId = useDeviceStore((state) => state.selectedDeviceId);
  const selectDevice = useDeviceStore((state) => state.selectDevice);

  useEffect(() => {
    if (selectedDeviceId === null && devices.length > 0) {
      selectDevice(devices[0].id);
    }
  }, [devices, selectedDeviceId, selectDevice]);

  const selectedDevice =
    devices.find((device) => device.id === selectedDeviceId) ?? null;

  return (
    <main className="app-shell">
      <AppHeader />
      <div className="app-content">
        <TransferDropzone targetDevice={selectedDevice} />
        <NearbyDevices
          devices={devices}
          selectedDeviceId={selectedDeviceId}
          onSelectDevice={selectDevice}
        />
        <RecentTransfers />
      </div>
    </main>
  );
}

export default App;
