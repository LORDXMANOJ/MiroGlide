import { ArrowRight } from "lucide-react";
import { Button } from "../../components";
import { Logo } from "../../shell/Logo";
import { TitleBar } from "../../shell/TitleBar";
import "./welcome.css";

const FEATURES = ["Notifications", "App windows", "Glide", "Clipboard", "Wireless"];

/** First-run welcome: one screen, one button. Shown once (settings key firstRun.welcomeSeen). */
export function WelcomeScreen({ onStart }: { onStart: () => void }) {
  return (
    <div className="app welcome">
      <TitleBar />
      <main className="welcome__hero">
        <div className="welcome__logo welcome__in" style={{ animationDelay: "0ms" }}>
          <Logo size={84} />
        </div>
        <h1 className="welcome__title welcome__in" style={{ animationDelay: "40ms" }}>
          Your phone, part of your PC.
        </h1>
        <p className="welcome__lead welcome__in" style={{ animationDelay: "80ms" }}>
          See and answer its notifications here, open its apps in windows, and move your mouse onto it.
        </p>
        <ul className="welcome__feats welcome__in" style={{ animationDelay: "120ms" }} aria-label="What MiroGlide does">
          {FEATURES.map((f) => (
            <li key={f}>{f}</li>
          ))}
        </ul>
        <div className="welcome__in" style={{ animationDelay: "160ms" }}>
          <Button variant="primary" size="lg" onClick={onStart} autoFocus>
            Get started
            <ArrowRight aria-hidden="true" size={18} />
          </Button>
        </div>
      </main>
    </div>
  );
}
