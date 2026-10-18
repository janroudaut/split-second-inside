// Injected with Page.addScriptToEvaluateOnNewDocument (lap-cdp.mjs --fakepad): a standard-mapping pad that is neutral until the page
// sets window.__rt = 1 (the harness does it after the race countdown), then holds the right trigger, so that the Gamepad API path of the page (gilrs web backend -> ss_pad::pump) is exercised without hardware.
// gilrs-core only emits events for changes after it first sees a pad, hence a pad that starts neutral.
(() => {
  const btn = (v) => ({ pressed: v > 0.5, touched: v > 0, value: v });
  const pad = () => {
    const on = window.__rt ?? 0;
    return { id: "Fake Xbox 360 Controller (XInput STANDARD GAMEPAD)", index: 0, connected: true, timestamp: performance.now(), mapping: "standard",
      axes: [0, 0, 0, 0], buttons: Array.from({ length: 17 }, (_, i) => btn(i === 7 ? on : 0)), vibrationActuator: null };
  };
  navigator.getGamepads = () => [pad(), null, null, null];
})();
