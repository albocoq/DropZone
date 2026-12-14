import { History } from "lucide-react";

function RecentTransfers() {
  return (
    <section className="recent-transfers glass-panel" aria-labelledby="recent-transfers-heading">
      <div className="recent-transfers-heading">
        <div className="recent-transfers-title">
          <History aria-hidden="true" size={15} />
          <h2 id="recent-transfers-heading">Transferts récents</h2>
        </div>
        <span className="transfer-count">0</span>
      </div>
      <p className="empty-transfers">Aucun transfert récent.</p>
    </section>
  );
}

export default RecentTransfers;
