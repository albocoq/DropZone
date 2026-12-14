import { Radar } from "lucide-react";

function AppHeader() {
  return (
    <header className="app-header glass-panel">
      <a className="brand" href="#transfer-dropzone" aria-label="Dropzone">
        <Radar aria-hidden="true" size={17} />
        <span>DROPZONE</span>
      </a>

      <nav className="main-navigation" aria-label="Navigation principale">
        <a className="nav-link nav-link-active" href="#transfer-dropzone">
          Transfert
        </a>
        <a className="nav-link" href="#nearby-devices">
          Appareils
        </a>
      </nav>

      <div className="network-status" role="status">
        <span className="status-dot" aria-hidden="true" />
        <span>Réseau local</span>
      </div>
    </header>
  );
}

export default AppHeader;
