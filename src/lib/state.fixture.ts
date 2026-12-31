import type { AppState } from "./api";

// Compared with the Rust side by the test in src-tauri/src/lib.rs.
export const states: AppState[] = [
  { "connection": { "state": "disconnected" }, "snapshot": null },
  { "connection": { "state": "bluetooth", "battery": 80 }, "snapshot": null },
  { "connection": { "state": "bluetooth", "battery": null }, "snapshot": null },
  { "connection": { "state": "vendorAppRunning" }, "snapshot": null },
  { "connection": { "state": "reading" }, "snapshot": null },
  {
    "connection": { "state": "ready" },
    "snapshot": {
      "revision": 295,
      "writable": true,
      "layers": [[0], [1], [2], [3]],
      "programmed": [false, true, false, false],
      "lighting": null,
      "lightingSaved": false,
      "settings": null
    }
  },
  {
    "connection": { "state": "ready" },
    "snapshot": {
      "revision": 295,
      "writable": true,
      "layers": [[0], [1], [2], [3]],
      "programmed": [false, true, false, false],
      "lighting": [4],
      "lightingSaved": true,
      "settings": [5]
    }
  },
  { "connection": { "state": "applying", "done": 1, "total": 2 }, "snapshot": null },
  { "connection": { "state": "uploading", "done": 3, "total": 32 }, "snapshot": null },
  { "connection": { "state": "failed", "message": "Why." }, "snapshot": null }
];
