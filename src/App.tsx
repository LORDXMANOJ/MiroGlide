import { NavProvider } from "./app/router";
import { PhoneProvider } from "./lib/phone";
import { SETTING_KEYS, SettingsProvider, useSetting, useSettings } from "./lib/settings";
import { Shell } from "./shell/Shell";
import { WelcomeScreen } from "./sections/welcome/WelcomeScreen";

function Root() {
  const { ready } = useSettings();
  const [welcomeSeen, setWelcomeSeen] = useSetting(SETTING_KEYS.welcomeSeen, false);

  // Wait for saved settings so returning users never see a flash of the welcome screen.
  if (!ready) return <div className="app" aria-busy="true" />;
  if (!welcomeSeen) return <WelcomeScreen onStart={() => setWelcomeSeen(true)} />;
  return (
    <NavProvider>
      <Shell />
    </NavProvider>
  );
}

export default function App() {
  return (
    <SettingsProvider>
      <PhoneProvider>
        <Root />
      </PhoneProvider>
    </SettingsProvider>
  );
}
