import { useCallback, useEffect, useRef, useState } from "react";
import { ArrowDownUp, Check, Info, Smartphone, X } from "lucide-react";
import { Button, EmptyState, PageHeader, SegmentedControl } from "../../components";
import { useNav } from "../../app/router";
import { usePhone } from "../../lib/phone";
import { CapturesTab } from "./CapturesTab";
import { FilesTab, ROOT } from "./FilesTab";
import { PhotosTab } from "./PhotosTab";
import { TransfersDrawer, TransfersProvider, useTransfers } from "./transfers";
import "./files.css";

type Tab = "files" | "photos" | "captures";
type Notice = { id: number; text: string; tone: "error" | "ok" } | null;

const TABS: { value: Tab; label: string }[] = [
  { value: "files", label: "Files" },
  { value: "photos", label: "Photos" },
  { value: "captures", label: "Captures" },
];

function CopiesButton() {
  const { running, open, setOpen } = useTransfers();
  return (
    <Button
      icon={<ArrowDownUp aria-hidden="true" />}
      aria-expanded={open}
      onClick={() => setOpen(!open)}
      className="files-copies-btn"
    >
      Copies
      {running > 0 && (
        <span className="files-copies-btn__count tabular" aria-label={`${running} copying`}>
          {running}
        </span>
      )}
    </Button>
  );
}

function NoPhoneHere() {
  const { go } = useNav();
  return (
    <div className="files-state files-state--page">
      <EmptyState
        icon={<Smartphone />}
        title="Connect your phone"
        description="Plug your phone in (or connect over Wi-Fi) to see its files and photos."
        action={<Button onClick={() => go("home")}>How to connect</Button>}
      />
    </div>
  );
}

/** Files & Media: phone files, the photo library, and screenshots / screen recordings. */
export function FilesPage() {
  const { params } = useNav();
  const { phone, online } = usePhone();
  const [tab, setTab] = useState<Tab>(() => (TABS.some((t) => t.value === params.tab) ? (params.tab as Tab) : "files"));
  const [path, setPath] = useState(ROOT);
  const [notice, setNotice] = useState<Notice>(null);
  const [autoShot, setAutoShot] = useState(params.action === "screenshot");
  const noticeId = useRef(0);

  // Follow navigation from other sections (e.g. Home's Screenshot button).
  useEffect(() => {
    if (TABS.some((t) => t.value === params.tab)) setTab(params.tab as Tab);
    if (params.action === "screenshot") setAutoShot(true);
  }, [params]);

  const notify = useCallback((text: string, tone: "error" | "ok" = "error") => {
    noticeId.current += 1;
    setNotice({ id: noticeId.current, text: text.replace(/^Error: /, ""), tone });
  }, []);

  useEffect(() => {
    if (!notice) return;
    const id = window.setTimeout(() => setNotice((n) => (n?.id === notice.id ? null : n)), notice.tone === "error" ? 8000 : 4000);
    return () => window.clearTimeout(id);
  }, [notice]);

  const serial = online && phone ? phone.serial : null;

  return (
    <TransfersProvider
      onFinished={(t) => {
        if (t.state === "failed") notify(`${t.name}: ${t.error ?? "the copy didn't finish"}`, "error");
      }}
    >
      <div className="mg-page files-page">
        <PageHeader
          title="Files & Media"
          description="Move files between your phone and PC, and see your photos and screen captures."
          actions={<CopiesButton />}
        />
        <div className="files-tabs">
          <SegmentedControl aria-label="Files & Media views" items={TABS} value={tab} onValueChange={(v) => setTab(v as Tab)} />
        </div>

        <div className="files-tabpanel" role="region" aria-label={TABS.find((t) => t.value === tab)?.label}>
          {tab === "captures" ? (
            <CapturesTab
              serial={serial}
              online={!!serial}
              autoShot={autoShot}
              onAutoShotDone={() => setAutoShot(false)}
              notify={notify}
            />
          ) : !serial ? (
            <NoPhoneHere />
          ) : tab === "files" ? (
            <FilesTab key={serial} serial={serial} path={path} setPath={setPath} notify={notify} />
          ) : (
            <PhotosTab key={serial} serial={serial} notify={notify} />
          )}
        </div>

        <TransfersDrawer onError={(m) => notify(m, "error")} />

        <div className="files-toast-region" aria-live="polite">
          {notice && (
            <div key={notice.id} className={`files-toast files-toast--${notice.tone}`} role={notice.tone === "error" ? "alert" : "status"}>
              {notice.tone === "ok" ? <Check aria-hidden="true" /> : <Info aria-hidden="true" />}
              <p>{notice.text}</p>
              <button type="button" className="files-icon-btn" aria-label="Dismiss" onClick={() => setNotice(null)}>
                <X aria-hidden="true" />
              </button>
            </div>
          )}
        </div>
      </div>
    </TransfersProvider>
  );
}
