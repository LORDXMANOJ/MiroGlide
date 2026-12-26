import { useEffect, useState } from "react";
import { Pause, Play } from "lucide-react";
import { GlassPanel } from "../../components";
import { usePhone } from "../../lib/phone";
import { ConnectAnimation, SCENE_MS } from "./ConnectAnimation";

const STEPS = [
  {
    title: "Turn on USB debugging",
    hint: "Settings › Developer options. Not there? Tap Build number 7 times in About phone.",
  },
  { title: "Plug in the USB cable", hint: "Connect your phone to this PC." },
  { title: "Tap Allow on your phone", hint: "Tick “Always allow” so you only do this once." },
];

function prefersReducedMotion() {
  return typeof window !== "undefined" && window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;
}

/**
 * Home when no phone is ready: looping how-to animation beside the 3 steps.
 * Disappears by itself once a phone connects (HomePage switches view).
 */
export function NoPhone() {
  const { phone, adb } = usePhone();
  const needsAllow = phone?.state === "unauthorized";
  const [scene, setScene] = useState(0);
  // paused: frozen by the Pause button. held: a step was picked (or reduced motion), so the
  // scene plays once and stays instead of moving on.
  const [paused, setPaused] = useState(false);
  const [held, setHeld] = useState(prefersReducedMotion);

  // Phone is plugged in but waiting for "Allow": hold on the last step.
  const shown = needsAllow ? 2 : scene;
  const running = !paused && !held && !needsAllow;

  useEffect(() => {
    if (!running) return;
    const id = window.setInterval(() => setScene((s) => (s + 1) % STEPS.length), SCENE_MS);
    return () => window.clearInterval(id);
  }, [running]);

  const pick = (i: number) => {
    setScene(i);
    setPaused(false);
    setHeld(true);
  };
  const togglePlay = () => {
    if (running) setPaused(true);
    else {
      setPaused(false);
      setHeld(false);
    }
  };

  let waitText = "Waiting for your phone…";
  if (adb && !adb.found) waitText = "MiroGlide can't find its phone tools (adb). Reinstall the app, or copy them into its bin folder.";
  else if (needsAllow) waitText = "Your phone is connected. Tap Allow on your phone to finish.";
  else if (phone?.state === "offline") waitText = "Your phone isn't answering. Unplug it and plug it back in.";

  return (
    <div className="nophone">
      <div className={["nophone__video", paused && "ca-paused"].filter(Boolean).join(" ")}>
        <ConnectAnimation scene={shown} />
        {!needsAllow && (
          <button
            type="button"
            className="nophone__pause"
            onClick={togglePlay}
            aria-label={running ? "Pause animation" : "Play animation"}
          >
            {running ? <Pause aria-hidden="true" size={14} /> : <Play aria-hidden="true" size={14} />}
          </button>
        )}
      </div>

      <GlassPanel as="section" className="nophone__steps" padding="lg" aria-labelledby="nophone-title">
        <h1 id="nophone-title" className="nophone__title">
          Connect your phone
        </h1>
        <ol className="nophone__list">
          {STEPS.map((s, i) => (
            <li key={s.title}>
              <button
                type="button"
                className={["step", shown === i && "step--current"].filter(Boolean).join(" ")}
                aria-current={shown === i ? "step" : undefined}
                onClick={() => pick(i)}
              >
                <span className="step__num tabular" aria-hidden="true">
                  {i + 1}
                </span>
                <span className="step__text">
                  <span className="step__title">{s.title}</span>
                  <span className="step__hint">{s.hint}</span>
                </span>
              </button>
            </li>
          ))}
        </ol>
        <p className={["nophone__wait", needsAllow && "nophone__wait--action"].filter(Boolean).join(" ")} role="status" aria-live="polite">
          <span className="nophone__pulse" aria-hidden="true" />
          {waitText}
        </p>
      </GlassPanel>
    </div>
  );
}
