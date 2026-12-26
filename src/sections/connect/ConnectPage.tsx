import { PageHeader } from "../../components";
import { AutoWifiCard } from "./AutoWifiCard";
import { OtherWays } from "./OtherWays";
import { PhoneList } from "./PhoneList";
import "./connect.css";

/** Connect: your phones, automatic Wi-Fi, and the manual ways to connect. */
export function ConnectPage() {
  return (
    <div className="mg-page connect">
      <PageHeader title="Connect" description="Your phones and how they connect: by USB cable or over Wi-Fi." />
      <PhoneList />
      <AutoWifiCard />
      <OtherWays />
    </div>
  );
}
