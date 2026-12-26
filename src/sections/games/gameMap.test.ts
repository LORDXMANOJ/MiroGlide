// Run: node --test src/sections/games/gameMap.test.ts
// @ts-expect-error no @types/node in this project
import test from "node:test";
// @ts-expect-error no @types/node in this project
import assert from "node:assert/strict";
import {
  WASD, ARROWS, conflicts, controlName, editorReducer, fit, hasKeys, isDirty, keyCap, keyName, keyRefused, openEditor, sameMap, unfinishedSticks,
  type Control, type EditorAction, type EditorState, type GameMap,
} from "./gameMap.ts";

const button = (id: string, key: string, pad: Control["pad"] = null): Control => ({ id, kind: "button", x: 0.5, y: 0.5, r: 0.07, pad, keys: key ? [key] : [] });
const map = (...controls: Control[]): GameMap => ({ version: 1, look: { speed: 1 }, controls });
const run = (s: EditorState, ...actions: EditorAction[]) => actions.reduce(editorReducer, s);

test("keys have plain names", () => {
  assert.deepEqual(["KeyW", "Digit1", "Numpad4", "ShiftLeft", "Mouse0", "F5", ""].map(keyName), ["W", "1", "Num 4", "Left Shift", "Left click", "F5", "No key"]);
  assert.deepEqual(["ArrowUp", "ShiftLeft", "WheelDown"].map(keyCap), ["↑", "Shift", "Wheel ↓"]);
  assert.ok(keyRefused("F8") && keyRefused("MetaLeft") && keyRefused("MediaPlayPause") && keyRefused(""));
  assert.equal(keyRefused("Tab"), null);
});

test("finds a key used twice, also inside one stick", () => {
  const stick: Control = { ...button("s", ""), kind: "stick", keys: ["KeyW", "KeyW", "KeyS", ""] };
  const found = conflicts(map(button("a", "KeyS"), stick, button("b", ""), button("c", "")));
  assert.deepEqual(found, [{ what: "KeyS", by: "key", ids: ["a", "s"] }, { what: "KeyW", by: "key", ids: ["s", "s"] }]);
});

test("finds a phone button used twice; a D-pad stick uses its directions", () => {
  assert.deepEqual(conflicts(map(button("a", "", "a"), button("b", "", "a"), button("c", "", "b"))), [{ what: "a", by: "pad", ids: ["a", "b"] }]);
  const dpad: Control = { ...button("s", "", "dpad"), kind: "stick" };
  assert.deepEqual(conflicts(map(dpad, button("u", "", "up"))), [{ what: "up", by: "pad", ids: ["s", "u"] }]);
});

test("a control stays whole on the picture", () => {
  const c = fit({ ...button("a", ""), x: 1.4, y: -1, r: 0.1 }, 2);
  assert.deepEqual([c.x, c.y, c.r], [0.95, 0.1, 0.1]);
  const tall = fit({ ...button("a", ""), r: 5 }, 0.5);
  assert.deepEqual([tall.x, tall.r], [0.5, 0.25]);
});

test("new controls get free keys, buttons and ids", () => {
  const s = run(openEditor(null), { type: "add", kind: "stick" }, { type: "add", kind: "stick" }, { type: "add", kind: "button" }, { type: "add", kind: "look" }, { type: "add", kind: "look" });
  assert.deepEqual(s.map.controls.map((c) => [c.id, c.kind, c.pad]), [["c1", "stick", "leftStick"], ["c2", "stick", "rightStick"], ["c3", "button", "a"], ["c4", "look", null]]);
  assert.deepEqual(s.map.controls.slice(0, 2).map((c) => c.keys), [WASD, ARROWS]);
  assert.equal(s.selected, "c4");
  assert.deepEqual(conflicts(s.map), []);
});

test("one drag is one undo; undo, redo and reset", () => {
  const start = openEditor(map(button("a", "KeyE")));
  const dragged = run(start, { type: "place", id: "a", x: 0.6, step: "d1" }, { type: "place", id: "a", x: 0.7, step: "d1" }, { type: "endStep" }, { type: "place", id: "a", x: 0.8, step: "d2" });
  assert.equal(dragged.past.length, 2);
  const undone = run(dragged, { type: "undo" });
  assert.equal(undone.map.controls[0].x, 0.7);
  assert.equal(run(undone, { type: "redo" }).map.controls[0].x, 0.8);
  const reset = run(dragged, { type: "reset" });
  assert.ok(!isDirty(reset));
  assert.equal(run(reset, { type: "undo" }).map.controls[0].x, 0.8);
});

test("the same value again is no change", () => {
  const start = openEditor(map(button("a", "KeyE")));
  assert.equal(run(start, { type: "key", id: "a", index: 0, code: "KeyE" }), start);
  assert.ok(isDirty(run(start, { type: "key", id: "a", index: 0, code: null })));
});

test("stick keys are set one by one and stay four", () => {
  const s = run(openEditor(null), { type: "add", kind: "stick" }, { type: "key", id: "c1", index: 2, code: null });
  assert.deepEqual(s.map.controls[0].keys, ["KeyW", "KeyA", "", "KeyD"]);
  assert.equal(unfinishedSticks(s.map).length, 1);
});

test("saving keeps undo and clears the unsaved mark; removing deselects", () => {
  let s = run(openEditor(null), { type: "add", kind: "button" });
  s = run(s, { type: "saved", map: s.map });
  assert.ok(!isDirty(s) && s.past.length === 1);
  s = run(s, { type: "remove", id: "c1" });
  assert.ok(isDirty(s) && s.selected === null);
});

test("compares maps by value, whatever the order of their fields", () => {
  assert.ok(sameMap(null, map()));
  const { id, ...rest } = button("a", "KeyE");
  assert.ok(sameMap(map(button("a", "KeyE")), map({ ...rest, id })));
});

test("names and keyboard readiness", () => {
  assert.equal(controlName(button("a", "Mouse0")), "Button Left click");
  assert.equal(controlName(button("a", "", "lt")), "Button LT");
  assert.ok(!hasKeys(map(button("a", "", "lt"))) && hasKeys(map(button("a", "KeyE"))) && !hasKeys(null));
});
