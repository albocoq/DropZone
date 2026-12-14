import { ArrowLeftRight, Radar, ShieldCheck } from "lucide-react";

export type AppView = "transfers" | "devices";

interface AppHeaderProps {
  activeView: AppView;
  onNavigate: (view: AppView) => void;
}

const NAV_ITEMS: Array<{
  id: AppView;
  label: string;
  Icon: typeof ArrowLeftRight | typeof ShieldCheck;
}> = [
  { id: "transfers", label: "Transfert", Icon: ArrowLeftRight },
  { id: "devices", label: "Appareils", Icon: ShieldCheck },
];

function AppHeader({ activeView, onNavigate }: AppHeaderProps) {
  return (
    <header className="app-header glass-panel">
      <button
        className="brand"
        type="button"
        aria-label="Dropzone, revenir aux transferts"
        onClick={() => onNavigate("transfers")}
      >
        <Radar aria-hidden="true" size={17} />
        <span>DROPZONE</span>
      </button>

      <nav className="main-navigation" aria-label="Navigation principale">
        {NAV_ITEMS.map(({ id, label, Icon }) => (
          <button
            className={`nav-link${activeView === id ? " nav-link-active" : ""}`}
            key={id}
            type="button"
            aria-current={activeView === id ? "page" : undefined}
            onClick={() => onNavigate(id)}
          >
            <Icon aria-hidden="true" size={14} />
            {label}
          </button>
        ))}
      </nav>

      <div className="network-status" role="status">
        <span className="status-dot" aria-hidden="true" />
        <span>Réseau local</span>
      </div>
    </header>
  );
}

export default AppHeader;
