import { useCallback, useEffect, useMemo, useState } from "react";
import { Package, RefreshCw } from "lucide-react";
import { Badge, Button, EmptyState, GlassPanel, SearchField, SegmentedControl, Switch } from "../../components";
import { formatBytes } from "../../lib/format";
import {
  toolsPackageDetails,
  toolsPackages,
  toolsProcesses,
  type PackageDetails,
  type ProcessInfo,
} from "../../lib/ipc";

const VIEWS = [
  { value: "running", label: "Running" },
  { value: "apps", label: "Installed apps" },
];

/** Inspector: what is running on the phone, and details for any installed app. */
export function InspectorTab({ serial }: { serial: string }) {
  const [view, setView] = useState("running");
  return (
    <div className="tools-inspector">
      <SegmentedControl items={VIEWS} value={view} onValueChange={setView} aria-label="Inspector view" />
      {view === "running" ? <Processes serial={serial} /> : <Apps serial={serial} />}
    </div>
  );
}

function useLoad<T>(load: () => Promise<T>) {
  const [data, setData] = useState<T | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const refresh = useCallback(() => {
    setBusy(true);
    setError(null);
    load()
      .then(setData)
      .catch((e) => setError(String(e)))
      .finally(() => setBusy(false));
  }, [load]);
  useEffect(refresh, [refresh]);
  return { data, error, busy, refresh };
}

function Processes({ serial }: { serial: string }) {
  const load = useCallback(() => toolsProcesses(serial), [serial]);
  const { data, error, busy, refresh } = useLoad<ProcessInfo[]>(load);
  const [query, setQuery] = useState("");
  const list = useMemo(() => {
    const q = query.trim().toLowerCase();
    return (data ?? []).filter((p) => !q || p.name.toLowerCase().includes(q) || String(p.pid) === q);
  }, [data, query]);

  return (
    <GlassPanel padding="none" className="tools-inspector__panel">
      <div className="tools-inspector__bar">
        <SearchField value={query} onValueChange={setQuery} placeholder="Search by name or number" aria-label="Search processes" />
        <span className="tools-inspector__count tabular" role="status">
          {busy ? "Loading…" : data ? `${list.length} of ${data.length}` : ""}
        </span>
        <Button icon={<RefreshCw size={16} />} onClick={refresh} disabled={busy}>
          Refresh
        </Button>
      </div>
      {error ? (
        <p className="tools-error" role="alert">
          {error}
        </p>
      ) : (
        <div className="tools-table-wrap selectable" tabIndex={0} aria-label="Running processes">
          <table className="tools-table">
            <thead>
              <tr>
                <th scope="col">Name</th>
                <th scope="col" className="num">
                  Memory
                </th>
                <th scope="col" className="num">
                  ID
                </th>
                <th scope="col">User</th>
              </tr>
            </thead>
            <tbody>
              {list.slice(0, 400).map((p) => (
                <tr key={p.pid}>
                  <td className="tools-table__name">{p.name}</td>
                  <td className="num tabular">{p.memoryKb ? formatBytes(p.memoryKb * 1024) : "—"}</td>
                  <td className="num tabular">{p.pid}</td>
                  <td className="tools-table__muted">{p.user}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </GlassPanel>
  );
}

function Apps({ serial }: { serial: string }) {
  const [includeSystem, setIncludeSystem] = useState(false);
  const load = useCallback(() => toolsPackages(serial, includeSystem), [serial, includeSystem]);
  const { data, error, busy, refresh } = useLoad<string[]>(load);
  const [query, setQuery] = useState("");
  const [selected, setSelected] = useState<string | null>(null);
  const list = useMemo(() => {
    const q = query.trim().toLowerCase();
    return (data ?? []).filter((p) => !q || p.toLowerCase().includes(q));
  }, [data, query]);

  return (
    <div className="tools-apps">
      <GlassPanel padding="none" className="tools-inspector__panel tools-apps__list">
        <div className="tools-inspector__bar">
          <SearchField value={query} onValueChange={setQuery} placeholder="Search apps" aria-label="Search apps" />
          <Button icon={<RefreshCw size={16} />} onClick={refresh} disabled={busy} aria-label="Refresh app list" />
        </div>
        <label className="tools-apps__system">
          <Switch aria-label="Include system apps" checked={includeSystem} onCheckedChange={setIncludeSystem} />
          <span>Include system apps</span>
          <span className="tools-inspector__count tabular" role="status">
            {busy ? "Loading…" : data ? list.length : ""}
          </span>
        </label>
        {error ? (
          <p className="tools-error" role="alert">
            {error}
          </p>
        ) : (
          <ul className="tools-apps__items" aria-label="Installed apps">
            {list.map((p) => (
              <li key={p}>
                <button
                  type="button"
                  className="tools-apps__item"
                  aria-current={p === selected ? "true" : undefined}
                  onClick={() => setSelected(p)}
                >
                  {p}
                </button>
              </li>
            ))}
          </ul>
        )}
      </GlassPanel>
      <GlassPanel className="tools-apps__details" aria-live="polite">
        {selected ? (
          <AppDetails serial={serial} pkg={selected} />
        ) : (
          <EmptyState icon={<Package />} title="Pick an app" description="Choose an app on the left to see its version, install dates and permissions." />
        )}
      </GlassPanel>
    </div>
  );
}

function AppDetails({ serial, pkg }: { serial: string; pkg: string }) {
  const load = useCallback(() => toolsPackageDetails(serial, pkg), [serial, pkg]);
  const { data, error, busy } = useLoad<PackageDetails>(load);
  if (error)
    return (
      <p className="tools-error" role="alert">
        {error}
      </p>
    );
  if (!data || busy) return <p className="tools-hint">Loading {pkg}…</p>;
  const rows: [string, string | null][] = [
    ["Version", data.versionName && `${data.versionName}${data.versionCode ? ` (${data.versionCode})` : ""}`],
    ["Built for Android API", data.targetSdk && `${data.targetSdk}${data.minSdk ? ` · works from ${data.minSdk}` : ""}`],
    ["Installed from", data.installer && data.installer !== "null" ? data.installer : "Unknown or pre-installed"],
    ["First installed", data.firstInstall],
    ["Last updated", data.lastUpdate],
    ["User ID", data.uid],
    ["Location", data.codePath],
  ];
  return (
    <div className="tools-details">
      <div className="tools-details__head">
        <h2 className="tools-details__title selectable">{data.packageName}</h2>
        <Badge tone={data.isSystem ? "amber" : "blue"}>{data.isSystem ? "System app" : "Installed by you"}</Badge>
      </div>
      <dl className="tools-details__grid selectable">
        {rows
          .filter(([, v]) => v)
          .map(([k, v]) => (
            <div key={k}>
              <dt>{k}</dt>
              <dd className="tabular">{v}</dd>
            </div>
          ))}
      </dl>
      <h3 className="tools-subhead">Allowed permissions ({data.grantedPermissions.length})</h3>
      {data.grantedPermissions.length ? (
        <ul className="tools-perms selectable">
          {data.grantedPermissions.map((p) => (
            <li key={p} title={p}>
              {p.replace(/^android\.permission\./, "")}
            </li>
          ))}
        </ul>
      ) : (
        <p className="tools-hint">This app has no permissions turned on.</p>
      )}
    </div>
  );
}
